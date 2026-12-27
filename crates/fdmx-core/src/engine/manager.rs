use crate::db::Db;
use crate::engine::ffmpeg::{self, Ffmpeg};
use crate::engine::http::{self, RequestContext};
use crate::engine::media_dl::{self, MediaDownloadContext};
use crate::engine::progress::LiveProgress;
use crate::engine::scheduler::{self as sched, Action};
use crate::engine::segmented::{
    self, plan_segments, TransferContext, INTENT_CANCEL, INTENT_PAUSE, INTENT_RUN,
};
use crate::engine::site::{self, YtDlp};
use crate::engine::tools::{self, ToolsStatus};
use crate::engine::torrent;
use crate::error::{Error, Result};
use crate::media;
use crate::models::*;
use crate::speed::{RateLimiter, SpeedMeter};
use crate::util;
use futures_util::StreamExt;
use librqbit::api::TorrentIdOrHash;
use librqbit::ManagedTorrent;
use parking_lot::{Mutex, RwLock};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, Notify};
use tokio_util::sync::CancellationToken;

pub const SPEED_WINDOW: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum EngineEvent {
    Progress {
        batch: ProgressBatch,
    },
    Changed {
        download: Download,
    },
    Removed {
        id: String,
    },
    Media {
        media: DetectedMedia,
    },
    MediaRemoved {
        url: String,
    },
    Notification {
        kind: String,
        title: String,
        body: String,
    },
}

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub version: String,
    pub exe_dir: Option<PathBuf>,
}

pub struct UploadReservation {
    pub download: Download,
    pub temp_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct BrowserVerification {
    pub filename: String,
    pub final_url: String,
    pub mime_type: Option<String>,
    pub total_bytes: u64,
    pub resumable: bool,
}

#[derive(Clone)]
pub struct TaskHandle {
    pub cancel: CancellationToken,
    pub intent: Arc<AtomicU8>,
    pub meter: Arc<SpeedMeter>,
    pub progress: Arc<LiveProgress>,
    pub segments: Arc<Mutex<Vec<Segment>>>,
    pub local: Arc<RateLimiter>,
    pub resumed_from: u64,
}

struct Inner {
    tasks: HashMap<String, TaskHandle>,
    scheduler_state: HashMap<String, bool>,
    speed_history: VecDeque<(i64, f64)>,
}

pub struct Engine {
    pub db: Arc<Db>,
    settings: RwLock<Settings>,
    client: RwLock<reqwest::Client>,
    pub events: broadcast::Sender<EngineEvent>,
    global: Arc<RateLimiter>,
    inner: Mutex<Inner>,
    detected: Mutex<HashMap<String, DetectedMedia>>,
    torrent_session: tokio::sync::OnceCell<Arc<librqbit::Session>>,
    torrents: Mutex<HashMap<String, Arc<ManagedTorrent>>>,
    torrent_progress: Mutex<HashMap<String, ActiveProgress>>,
    torrent_locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    cfg: EngineConfig,
    ffmpeg_cache: Mutex<Option<Option<Ffmpeg>>>,
    ytdlp_cache: Mutex<Option<Option<YtDlp>>>,
    started: AtomicBool,
    notify: Notify,
}

impl Engine {
    pub fn new(db: Arc<Db>, cfg: EngineConfig) -> Result<Arc<Self>> {
        let stored = db.get_settings()?;
        let had_stored_settings = stored.is_some();
        let mut settings: Settings = stored
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default();
        // 1.3.0 turns launch-on-startup on by default. Upgrade existing
        // installs once; afterwards the user's setting is respected.
        if !db.get_app_flag("autostart_default_130").unwrap_or(false) {
            settings.launch_on_startup = true;
            db.set_app_flag("autostart_default_130", true)?;
            if had_stored_settings {
                if let Ok(json) = serde_json::to_string(&settings) {
                    db.set_settings(&json)?;
                }
            }
        }
        settings.clamp();
        let client = http::build_client(&settings.proxy, settings.connection_timeout_secs)?;
        let (events, _) = broadcast::channel(512);
        Ok(Arc::new(Self {
            db,
            settings: RwLock::new(settings.clone()),
            client: RwLock::new(client),
            events,
            global: Arc::new(RateLimiter::new(settings.global_speed_limit)),
            inner: Mutex::new(Inner {
                tasks: HashMap::new(),
                scheduler_state: HashMap::new(),
                speed_history: VecDeque::new(),
            }),
            detected: Mutex::new(HashMap::new()),
            torrent_session: tokio::sync::OnceCell::new(),
            torrents: Mutex::new(HashMap::new()),
            torrent_progress: Mutex::new(HashMap::new()),
            torrent_locks: Mutex::new(HashMap::new()),
            cfg,
            ffmpeg_cache: Mutex::new(None),
            ytdlp_cache: Mutex::new(None),
            started: AtomicBool::new(false),
            notify: Notify::new(),
        }))
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().clone()
    }

    pub fn client(&self) -> reqwest::Client {
        self.client.read().clone()
    }

    pub async fn suggest_filename(&self, req: &AddDownloadRequest) -> Option<String> {
        if req
            .method
            .as_deref()
            .is_some_and(|m| !m.eq_ignore_ascii_case("GET"))
        {
            return None;
        }
        let requested_kind = req.kind.as_deref().unwrap_or("");
        if requested_kind.is_empty() && site::is_supported_page(&req.url) {
            return None;
        }
        if !matches!(DownloadKind::parse(requested_kind), DownloadKind::Http) {
            return None;
        }
        let settings = self.settings();
        let ctx = RequestContext {
            headers: req
                .headers
                .as_ref()
                .map(|h| h.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                .unwrap_or_default(),
            cookies: req.cookies.clone(),
            user_agent: req
                .user_agent
                .clone()
                .or_else(|| Some(settings.user_agent.clone())),
            username: req.username.clone(),
            password: req.password.clone(),
            referer: req.referer.clone(),
            method: req.method.clone(),
            body: req.body.clone(),
            content_type: req.content_type.clone(),
        };
        let client = self.client();
        let probe = tokio::time::timeout(
            Duration::from_secs(8),
            http::probe(&client, &req.url, &ctx, &settings.user_agent),
        )
        .await
        .ok()?
        .ok()?;
        let source = filename_source(req);
        let existing = req
            .filename
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| util::filename_from_url(&req.url));
        let name = resolve_http_filename_with_final_url(
            &existing,
            probe.filename.as_deref(),
            probe.mime.as_deref(),
            probe.magic_extension(),
            &source,
            req.title.as_deref(),
            Some(&probe.final_url),
        );
        (!name.is_empty()).then_some(name)
    }

    pub fn log_diagnostic(&self, event: &str, fields: serde_json::Value) {
        let enabled = self.settings.read().diagnostics || crate::diagnostics::env_enabled();
        if enabled {
            let _ = crate::diagnostics::append("engine", event, fields);
        }
    }

    pub async fn verify_browser_download(
        &self,
        req: &AddDownloadRequest,
    ) -> Result<BrowserVerification> {
        let settings = self.settings();
        let ctx = request_context(req, &settings);
        let timeout = Duration::from_secs(settings.connection_timeout_secs.clamp(5, 20));
        let probe = match tokio::time::timeout(
            timeout,
            http::verify_download(&self.client(), &req.url, &ctx, &settings.user_agent),
        )
        .await
        {
            Ok(Ok(probe)) => probe,
            Ok(Err(error)) => {
                let message = diagnostic_error(&error);
                self.log_diagnostic(
                    "browser_verify",
                    serde_json::json!({
                        "url": crate::diagnostics::sanitize_url(&req.url),
                        "method": "GET",
                        "ok": false,
                        "reason": message,
                    }),
                );
                return Err(Error::Message(message));
            }
            Err(_) => {
                let message = format!(
                    "timed out after {} seconds while checking the download",
                    timeout.as_secs()
                );
                self.log_diagnostic(
                    "browser_verify",
                    serde_json::json!({
                        "url": crate::diagnostics::sanitize_url(&req.url),
                        "method": "GET",
                        "ok": false,
                        "reason": message,
                    }),
                );
                return Err(Error::Message(message));
            }
        };

        let source = filename_source(req);
        let existing = req
            .filename
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| util::filename_from_url(&req.url));
        let expected_html = filename_expects_html(&existing);
        let html = probe.looks_like_html();
        if html && !expected_html {
            let message = "the server returned an HTML page instead of a file".to_string();
            self.log_diagnostic(
                "browser_verify",
                self.probe_diagnostic(&req.url, "GET", &probe, Some(&message)),
            );
            return Err(Error::Message(message));
        }
        let filename = resolve_http_filename_with_final_url(
            &existing,
            probe.filename.as_deref(),
            probe.mime.as_deref(),
            probe.magic_extension(),
            &source,
            req.title.as_deref(),
            Some(&probe.final_url),
        );
        self.log_diagnostic(
            "browser_verify",
            self.probe_diagnostic(&req.url, "GET", &probe, None),
        );
        Ok(BrowserVerification {
            filename,
            final_url: probe.final_url,
            mime_type: probe.mime,
            total_bytes: probe.total_bytes,
            resumable: probe.resumable,
        })
    }

    fn probe_diagnostic(
        &self,
        url: &str,
        method: &str,
        probe: &http::ProbeInfo,
        reason: Option<&str>,
    ) -> serde_json::Value {
        let head = probe.head.as_ref();
        serde_json::json!({
            "url": crate::diagnostics::sanitize_url(url),
            "finalUrl": crate::diagnostics::sanitize_url(&probe.final_url),
            "method": method,
            "status": probe.status,
            "headStatus": head.map(|head| head.status),
            "headFinalUrl": head.map(|head| crate::diagnostics::sanitize_url(&head.final_url)),
            "headContentType": head.and_then(|head| head.mime.clone()),
            "headContentDisposition": head.and_then(|head| head.content_disposition.clone()),
            "headFilename": head.and_then(|head| head.filename.clone()),
            "contentType": probe.mime,
            "contentDisposition": probe.content_disposition,
            "filename": probe.filename,
            "totalBytes": probe.total_bytes,
            "resumable": probe.resumable,
            "usedGet": probe.used_get,
            "fallbackReason": probe.fallback_reason,
            "firstBytes": probe.first_bytes.len(),
            "magicExtension": probe.magic_extension(),
            "reason": reason,
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<EngineEvent> {
        self.events.subscribe()
    }

    pub fn version(&self) -> String {
        self.cfg.version.clone()
    }

    pub fn start(self: &Arc<Self>) {
        if self.started.swap(true, Ordering::SeqCst) {
            return;
        }
        let resume = self.settings.read().resume_on_start;
        match self.db.mark_interrupted(resume) {
            Ok(list) => {
                for dl in list {
                    self.emit_changed(&dl);
                }
            }
            Err(e) => tracing::warn!("failed to recover interrupted downloads: {e}"),
        }
        if let Err(e) =
            crate::util::ensure_dir(std::path::Path::new(&self.settings.read().download_dir))
        {
            tracing::warn!("could not create default download directory: {e}");
        }
        let engine = self.clone();
        tokio::spawn(async move { ticker_loop(engine).await });
        let engine = self.clone();
        tokio::spawn(async move { dispatch_loop(engine).await });
        let engine = self.clone();
        tokio::spawn(async move { scheduler_loop(engine).await });
        self.notify.notify_waiters();
    }

    pub fn apply_settings(&self, mut settings: Settings) -> Result<Settings> {
        settings.clamp();
        let client = http::build_client(&settings.proxy, settings.connection_timeout_secs)?;
        self.db
            .set_settings(&serde_json::to_string(&settings).unwrap_or_default())?;
        self.global.set_rate(settings.global_speed_limit);
        if let Some(session) = self.torrent_session.get() {
            torrent::update_session_limits(session, &settings);
        }
        *self.client.write() = client;
        *self.settings.write() = settings.clone();
        self.notify.notify_waiters();
        Ok(settings)
    }

    pub fn add_download(&self, req: AddDownloadRequest) -> Result<Download> {
        let settings = self.settings();
        let torrent_data = req
            .torrent_data
            .as_deref()
            .map(str::trim)
            .filter(|data| !data.is_empty())
            .map(str::to_string);
        let magnet = req.url.trim().starts_with("magnet:");
        if let Some(data) = &torrent_data {
            torrent::validate_torrent_base64(data)?;
        }
        let mut url = req.url.trim().to_string();
        if url.is_empty() && torrent_data.is_none() {
            return Err(Error::Message("a URL is required".into()));
        }
        let source = filename_source(&req);
        let has_supplied_filename = req
            .filename
            .as_deref()
            .is_some_and(|f| !f.trim().is_empty());
        let custom_filename = has_supplied_filename && source == "user";
        let browser_filename = has_supplied_filename && source == "browser";
        let requested_kind = req.kind.as_deref().unwrap_or("");
        let mut kind = DownloadKind::parse(requested_kind);
        if magnet || torrent_data.is_some() {
            kind = DownloadKind::Torrent;
        }
        let site_audio = req.audio_only.unwrap_or(false);
        if matches!(kind, DownloadKind::Http)
            && requested_kind.is_empty()
            && site::is_supported_page(&url)
        {
            kind = DownloadKind::Site;
        }
        let source_kind = if magnet {
            "magnet"
        } else if torrent_data.is_some() {
            "file"
        } else {
            "url"
        };
        if kind == DownloadKind::Torrent {
            if source_kind == "url" {
                if !url.contains("://") {
                    url = format!("https://{url}");
                }
                let parsed = url::Url::parse(&url).map_err(|_| Error::InvalidUrl(url.clone()))?;
                if !matches!(parsed.scheme(), "http" | "https") {
                    return Err(Error::InvalidUrl(url.clone()));
                }
            } else if url.is_empty() {
                let name = req
                    .torrent_name
                    .clone()
                    .or_else(|| req.title.clone())
                    .unwrap_or_else(|| "torrent".into());
                url = format!("torrent://{}", util::sanitize_filename(&name));
            }
        } else {
            if !url.contains("://") {
                url = format!("https://{url}");
            }
            let parsed = url::Url::parse(&url).map_err(|_| Error::InvalidUrl(url.clone()))?;
            if !matches!(parsed.scheme(), "http" | "https") {
                return Err(Error::InvalidUrl(url.clone()));
            }
        }
        if !matches!(kind, DownloadKind::Torrent)
            && matches!(kind, DownloadKind::Http)
            && !req.allow_duplicate.unwrap_or(false)
            && self.db.find_active_by_url(&url)?.is_some()
        {
            return Err(Error::Duplicate);
        }
        if kind == DownloadKind::Torrent
            && source_kind != "file"
            && !req.allow_duplicate.unwrap_or(false)
            && self.db.find_active_by_url(&url)?.is_some()
        {
            return Err(Error::Duplicate);
        }

        let mut filename = if custom_filename || browser_filename {
            util::sanitize_filename(req.filename.as_deref().unwrap())
        } else if kind == DownloadKind::Torrent {
            let name = req
                .torrent_name
                .clone()
                .or_else(|| torrent::magnet_name(&url))
                .or_else(|| req.title.clone())
                .unwrap_or_else(|| "torrent".into());
            let name = util::sanitize_filename(&name);
            if name.is_empty() {
                "torrent".into()
            } else {
                name
            }
        } else if matches!(
            kind,
            DownloadKind::Hls | DownloadKind::Dash | DownloadKind::Site
        ) {
            let title = req
                .title
                .clone()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| util::filename_from_url(&url));
            let stem = Path::new(&title)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("video");
            let ext = if matches!(kind, DownloadKind::Site) && site_audio {
                "m4a"
            } else {
                "mp4"
            };
            format!("{}.{}", util::sanitize_filename(stem), ext)
        } else {
            util::filename_from_url(&url)
        };
        if kind != DownloadKind::Torrent && Path::new(&filename).extension().is_none() {
            filename = format!("{filename}.bin");
        }

        let directory = req
            .directory
            .clone()
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| settings.download_dir.clone());
        let dir_path = PathBuf::from(&directory);
        if !dir_path.is_absolute() {
            return Err(Error::Message(
                "download directory must be an absolute path".into(),
            ));
        }
        util::ensure_dir(&dir_path)?;

        let extension = util::extension_of(&filename);
        let category = if let Some(c) = req.category.filter(|c| !c.trim().is_empty()) {
            c
        } else if kind == DownloadKind::Torrent {
            "Other".to_string()
        } else if settings.auto_categorize {
            util::categorize(&extension, &self.custom_category_extensions())
        } else {
            "Other".to_string()
        };

        let mut unique_filename = false;
        let (final_path, temp_path) = if kind == DownloadKind::Torrent {
            (None, None)
        } else {
            let final_path = util::unique_path(&dir_path, &filename);
            if let Some(name) = final_path.file_name().and_then(|name| name.to_str()) {
                if name != filename {
                    filename = name.to_string();
                    unique_filename = true;
                }
            }
            let temp_path = PathBuf::from(format!("{}.fdmxpart", final_path.display()));
            (Some(final_path), Some(temp_path))
        };

        let cookies_enc = req.cookies.as_deref().map(crate::secret::protect);
        let password_enc = req.password.as_deref().map(crate::secret::protect);
        let headers_json = req.headers.clone().map(|h| {
            serde_json::to_value(h.into_iter().collect::<Vec<_>>())
                .unwrap_or(serde_json::Value::Null)
        });

        let stored_source = if custom_filename {
            "user"
        } else if browser_filename {
            "browser"
        } else {
            "url"
        };
        let mut meta = serde_json::json!({
            "customFilename": custom_filename,
            "filenameSource": stored_source,
            "uniqueFilename": unique_filename,
            "headers": headers_json,
            "cookiesEnc": cookies_enc,
            "username": req.username,
            "passwordEnc": password_enc,
            "userAgent": req.user_agent,
            "referer": req.referer.clone().or_else(|| req.headers.as_ref().and_then(|h| {
                h.iter().find(|(k, _)| k.eq_ignore_ascii_case("referer")).map(|(_, v)| v.clone())
            })),
            "mediaUrl": if matches!(kind, DownloadKind::Hls | DownloadKind::Dash) { Some(url.clone()) } else { None },
            "variantId": req.variant_id,
            "title": req.title,
            "sourcePage": req.source_page.clone().or(req.referer.clone()),
            "siteFormat": req.format,
            "siteAudioOnly": site_audio,
            "method": req.method.clone().map(|m| m.to_ascii_uppercase()),
            "postBodyEnc": req.body.as_deref().filter(|b| !b.is_empty()).map(crate::secret::protect),
            "contentType": req.content_type.clone(),
        });
        if kind == DownloadKind::Torrent {
            let source = torrent_data.clone().unwrap_or_else(|| url.clone());
            if let Some(object) = meta.as_object_mut() {
                object.insert(
                    "torrent".into(),
                    torrent::build_source_meta(source_kind, &source, Some(&filename)),
                );
            }
        }

        let now = util::now_rfc3339();
        let dl = Download {
            id: uuid::Uuid::new_v4().to_string(),
            url,
            final_url: None,
            filename,
            directory,
            file_path: final_path.map(|path| path.to_string_lossy().to_string()),
            temp_path: temp_path.map(|path| path.to_string_lossy().to_string()),
            category,
            kind,
            status: if req.start_now == Some(false) {
                DownloadStatus::Paused
            } else {
                DownloadStatus::Queued
            },
            total_bytes: 0,
            downloaded_bytes: 0,
            resumable: kind == DownloadKind::Torrent,
            connections: if kind == DownloadKind::Torrent {
                0
            } else {
                req.connections
                    .unwrap_or(settings.max_connections)
                    .clamp(1, 32)
            },
            active_connections: 0,
            priority: req.priority.unwrap_or(settings.default_priority),
            speed_limit: req.speed_limit.filter(|v| *v > 0),
            max_connections: req.connections.map(|c| c.clamp(1, 32)),
            mime_type: None,
            etag: None,
            last_modified: None,
            checksum_algorithm: req.checksum.as_ref().map(|c| c.algorithm.clone()),
            checksum_expected: req.checksum.as_ref().map(|c| c.expected.clone()),
            checksum_actual: None,
            error: None,
            retry_count: 0,
            created_at: now.clone(),
            started_at: None,
            completed_at: None,
            updated_at: now,
            peak_speed: 0,
            meta: Some(meta),
        };
        self.db.save_download(&dl)?;
        if dl.status == DownloadStatus::Queued {
            self.db.enqueue(&dl.id)?;
        }
        self.db.log_event(Some(&dl.id), "added", Some(&dl.url))?;
        self.emit_changed(&dl);
        self.notify.notify_waiters();
        Ok(dl)
    }

    pub fn reserve_upload(&self, req: UploadRequest) -> Result<UploadReservation> {
        let settings = self.settings();
        let declared = req
            .filename
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| req.title.as_deref().filter(|s| !s.trim().is_empty()))
            .map(str::to_string)
            .unwrap_or_else(|| util::filename_from_url(&req.url));
        let declared = util::sanitize_filename(&declared);
        let mime = req
            .mime
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let mut filename = if util::has_usable_extension(&declared) {
            declared
        } else {
            util::apply_mime_extension(&declared, mime.as_deref())
        };
        let directory = settings.download_dir.clone();
        let dir_path = PathBuf::from(&directory);
        if !dir_path.is_absolute() {
            return Err(Error::Message(
                "download directory must be an absolute path".into(),
            ));
        }
        util::ensure_dir(&dir_path)?;
        let category = if settings.auto_categorize {
            util::categorize(
                &util::extension_of(&filename),
                &self.custom_category_extensions(),
            )
        } else {
            "Other".to_string()
        };
        let name_path = Path::new(&filename);
        let stem = name_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("download")
            .to_string();
        let ext = name_path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| format!(".{s}"))
            .unwrap_or_default();
        let mut suffix = 0u32;
        let (final_path, temp_path) = loop {
            let candidate = if suffix == 0 {
                filename.clone()
            } else {
                format!("{stem} ({suffix}){ext}")
            };
            let final_path = dir_path.join(&candidate);
            let temp_path = PathBuf::from(format!("{}.fdmxpart", final_path.display()));
            if !final_path.exists() && !temp_path.exists() {
                match std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&temp_path)
                {
                    Ok(_) => break (final_path, temp_path),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        suffix += 1;
                        continue;
                    }
                    Err(e) => return Err(e.into()),
                }
            }
            suffix += 1;
            if suffix > 100_000 {
                return Err(Error::Message(
                    "could not reserve an upload filename".into(),
                ));
            }
        };
        if let Some(name) = final_path.file_name().and_then(|s| s.to_str()) {
            filename = name.to_string();
        }
        let inline = req.url.starts_with("data:") || req.url.starts_with("blob:");
        let stored_url = if inline || req.url.trim().is_empty() {
            req.source_page
                .clone()
                .or_else(|| req.referer.clone())
                .or_else(|| req.title.clone())
                .unwrap_or_else(|| filename.clone())
        } else {
            req.url.clone()
        };
        let cookies_enc = req.cookies.as_deref().map(crate::secret::protect);
        let headers_json = req.headers.as_ref().map(|h| {
            serde_json::to_value(
                h.iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect::<Vec<_>>(),
            )
            .unwrap_or(serde_json::Value::Null)
        });
        let now = util::now_rfc3339();
        let meta = serde_json::json!({
            "headers": headers_json,
            "cookiesEnc": cookies_enc,
            "userAgent": req.user_agent,
            "referer": req.referer,
            "sourcePage": req.source_page,
            "title": req.title,
            "uploaded": true,
            "originalUrl": if inline { None } else { Some(req.url) },
            "expectedBytes": req.total_bytes,
        });
        let dl = Download {
            id: uuid::Uuid::new_v4().to_string(),
            url: stored_url,
            final_url: None,
            filename,
            directory,
            file_path: Some(final_path.to_string_lossy().to_string()),
            temp_path: Some(temp_path.to_string_lossy().to_string()),
            category,
            kind: DownloadKind::Http,
            status: DownloadStatus::Downloading,
            total_bytes: req.total_bytes.unwrap_or(0),
            downloaded_bytes: 0,
            resumable: false,
            connections: 1,
            active_connections: 0,
            priority: settings.default_priority,
            speed_limit: None,
            max_connections: None,
            mime_type: mime,
            etag: None,
            last_modified: None,
            checksum_algorithm: None,
            checksum_expected: None,
            checksum_actual: None,
            error: None,
            retry_count: 0,
            created_at: now.clone(),
            started_at: Some(now.clone()),
            completed_at: None,
            updated_at: now,
            peak_speed: 0,
            meta: Some(meta),
        };
        Ok(UploadReservation {
            download: dl,
            temp_path,
        })
    }

    pub fn finish_upload(&self, reservation: UploadReservation) -> Result<Download> {
        let mut dl = reservation.download;
        let temp = reservation.temp_path;
        if !temp.exists() {
            return Err(Error::Message("the browser upload was not received".into()));
        }
        let dir = PathBuf::from(&dl.directory);
        let mut final_path = dl
            .file_path
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| dir.join(&dl.filename));
        if final_path.exists() {
            final_path = util::unique_path(&dir, &dl.filename);
        }
        if let Some(parent) = final_path.parent() {
            util::ensure_dir(parent)?;
        }
        std::fs::rename(&temp, &final_path)?;
        let len = std::fs::metadata(&final_path)?.len();
        if let Some(name) = final_path.file_name().and_then(|s| s.to_str()) {
            dl.filename = name.to_string();
        }
        dl.file_path = Some(final_path.to_string_lossy().to_string());
        dl.temp_path = None;
        dl.status = DownloadStatus::Completed;
        dl.total_bytes = len;
        dl.downloaded_bytes = len;
        dl.active_connections = 0;
        dl.resumable = false;
        dl.error = None;
        let now = util::now_rfc3339();
        dl.completed_at = Some(now.clone());
        dl.updated_at = now;
        self.db.save_download(&dl)?;
        let _ = self.db.log_event(Some(&dl.id), "added", Some(&dl.url));
        let _ = self
            .db
            .log_event(Some(&dl.id), "completed", Some(&util::human_bytes(len)));
        self.emit_changed(&dl);
        let notifications = self.settings.read().notifications.clone();
        if notifications.enabled && notifications.on_completed {
            self.send_notification("completed", "Download complete".into(), dl.filename.clone());
        }
        Ok(dl)
    }

    pub(crate) fn custom_category_extensions(&self) -> Vec<(String, Vec<String>)> {
        self.db
            .list_categories()
            .unwrap_or_default()
            .into_iter()
            .filter(|c| !c.builtin)
            .map(|c| (c.name, c.extensions))
            .collect()
    }

    pub fn add_media_download(
        &self,
        url: String,
        variant_id: String,
        kind: String,
        title: Option<String>,
        page_url: Option<String>,
        directory: Option<String>,
        headers: Option<HashMap<String, String>>,
        cookies: Option<String>,
        referer: Option<String>,
        user_agent: Option<String>,
    ) -> Result<Download> {
        let req = AddDownloadRequest {
            url: url.clone(),
            directory,
            kind: Some(kind),
            title: title.clone(),
            referer: referer.clone(),
            headers,
            cookies,
            variant_id: Some(variant_id),
            source_page: page_url,
            user_agent,
            allow_duplicate: Some(true),
            ..Default::default()
        };
        self.add_download(req)
    }

    async fn torrent_session(&self) -> Result<Arc<librqbit::Session>> {
        let settings = self.settings();
        self.torrent_session
            .get_or_try_init(|| async {
                let directory = PathBuf::from(&settings.download_dir);
                util::ensure_dir(&directory)?;
                librqbit::Session::new_with_opts(directory, torrent::session_options(&settings))
                    .await
                    .map_err(|error| {
                        Error::Message(format!("could not start the torrent engine: {error}"))
                    })
            })
            .await
            .cloned()
    }

    fn torrent_lock(&self, id: &str) -> Arc<tokio::sync::Mutex<()>> {
        self.torrent_locks
            .lock()
            .entry(id.to_string())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    fn torrent_running(&self) -> usize {
        self.torrent_progress
            .lock()
            .values()
            .filter(|progress| !progress.seeding)
            .count()
    }

    pub fn torrent_files(&self, id: &str) -> Result<Vec<TorrentFileEntry>> {
        let handle = self
            .torrents
            .lock()
            .get(id)
            .cloned()
            .ok_or_else(|| Error::Message("this torrent is not active".into()))?;
        torrent::files(&handle)
    }

    pub async fn set_torrent_files(&self, id: &str, selected: &[usize]) -> Result<Download> {
        let session = self.torrent_session().await?;
        let handle = self
            .torrents
            .lock()
            .get(id)
            .cloned()
            .ok_or_else(|| Error::Message("this torrent is not active".into()))?;
        let files = torrent::files(&handle)?;
        let selected: HashSet<usize> = selected
            .iter()
            .copied()
            .filter(|index| *index < files.len())
            .collect();
        if selected.is_empty() {
            return Err(Error::Message("select at least one file".into()));
        }
        session
            .update_only_files(&handle, &selected)
            .await
            .map_err(|error| Error::Message(format!("could not update torrent files: {error}")))?;
        let mut dl = self.db.get_download(id)?.ok_or(Error::NotFound)?;
        let mut meta_files = files;
        for file in &mut meta_files {
            file.selected = selected.contains(&file.index);
        }
        if let Some(meta) = dl.meta.as_mut().and_then(|meta| meta.get_mut("torrent")) {
            if let Some(object) = meta.as_object_mut() {
                object.insert(
                    "files".into(),
                    serde_json::to_value(&meta_files).unwrap_or(serde_json::Value::Null),
                );
            }
        }
        dl.updated_at = util::now_rfc3339();
        self.db.save_download(&dl)?;
        self.emit_changed(&dl);
        Ok(dl)
    }

    fn start_torrent_task(self: &Arc<Self>, mut dl: Download) {
        let settings = self.settings();
        let was_new = dl.started_at.is_none();
        dl.status = DownloadStatus::Downloading;
        dl.active_connections = 0;
        dl.updated_at = util::now_rfc3339();
        if was_new {
            dl.started_at = Some(dl.updated_at.clone());
        }
        if let Err(error) = self.db.save_download(&dl) {
            tracing::warn!("failed to persist torrent start: {error}");
        }
        let _ = self.db.log_event(Some(&dl.id), "started", None);
        self.torrent_progress.lock().insert(
            dl.id.clone(),
            ActiveProgress {
                id: dl.id.clone(),
                downloaded: dl.downloaded_bytes,
                total: dl.total_bytes,
                speed: 0.0,
                average: 0.0,
                peak: dl.peak_speed as f64,
                connections: 0,
                eta: None,
                segments_done: 0,
                segments_total: 0,
                uploaded: 0,
                upload_speed: 0.0,
                peers: 0,
                seeders: 0,
                ratio: 0.0,
                torrent: true,
                seeding: false,
            },
        );
        self.emit_changed(&dl);
        if was_new && settings.notifications.enabled && settings.notifications.on_started {
            self.send_notification("started", "Download started".into(), dl.filename.clone());
        }
        let engine = self.clone();
        tokio::spawn(async move {
            let result = engine.load_torrent(&mut dl).await;
            if let Err(error) = result {
                engine.fail_torrent(dl, error);
            }
        });
    }

    async fn load_torrent(&self, dl: &mut Download) -> Result<()> {
        let lock = self.torrent_lock(&dl.id);
        let _guard = lock.lock().await;
        if self
            .db
            .get_download(&dl.id)?
            .map(|current| current.status != DownloadStatus::Downloading)
            .unwrap_or(true)
        {
            self.torrent_progress.lock().remove(&dl.id);
            return Ok(());
        }
        let settings = self.settings();
        let session = self.torrent_session().await?;
        let existing = self.torrents.lock().get(&dl.id).cloned();
        let handle = if let Some(handle) = existing {
            handle
        } else {
            let mut options = torrent::add_options(dl, &settings);
            options.only_files = torrent::only_files(dl);
            let response = session
                .add_torrent(torrent::source(dl)?, Some(options))
                .await
                .map_err(|error| Error::Message(format!("could not add torrent: {error}")))?;
            let handle = response.into_handle().ok_or_else(|| {
                Error::Message("the torrent did not produce a download handle".into())
            })?;
            self.torrents.lock().insert(dl.id.clone(), handle.clone());
            handle
        };
        if handle.is_paused() {
            session
                .unpause(&handle)
                .await
                .map_err(|error| Error::Message(format!("could not start torrent: {error}")))?;
        }
        let current = self.db.get_download(&dl.id)?;
        if current
            .map(|current| current.status != DownloadStatus::Downloading)
            .unwrap_or(true)
        {
            self.torrent_progress.lock().remove(&dl.id);
            self.torrents.lock().remove(&dl.id);
            let _ = session
                .delete(TorrentIdOrHash::Hash(handle.info_hash()), false)
                .await;
            return Ok(());
        }
        let destination = torrent::destination(dl, &handle)?;
        let info_hash = torrent::info_hash(&handle);
        dl.filename = destination.name.clone();
        dl.file_path = Some(destination.path.to_string_lossy().to_string());
        dl.total_bytes = destination.total;
        dl.resumable = true;
        torrent::update_meta_files(dl, &destination, &info_hash);
        if let Some(progress) = self.torrent_progress.lock().get_mut(&dl.id) {
            progress.total = dl.total_bytes;
            progress.downloaded = progress.downloaded.max(dl.downloaded_bytes);
        }
        dl.updated_at = util::now_rfc3339();
        self.db.save_download(dl)?;
        self.emit_changed(dl);
        Ok(())
    }

    fn fail_torrent(&self, mut dl: Download, error: Error) {
        self.torrent_progress.lock().remove(&dl.id);
        let handle = self.torrents.lock().remove(&dl.id);
        if let Some(handle) = handle {
            if let Some(session) = self.torrent_session.get().cloned() {
                tokio::spawn(async move {
                    let _ = session
                        .delete(TorrentIdOrHash::Hash(handle.info_hash()), false)
                        .await;
                });
            }
        }
        if self
            .db
            .get_download(&dl.id)
            .ok()
            .flatten()
            .map(|current| current.status != DownloadStatus::Downloading)
            .unwrap_or(false)
        {
            return;
        }
        dl.status = DownloadStatus::Failed;
        dl.error = Some(error.to_string());
        dl.active_connections = 0;
        dl.retry_count = dl.retry_count.saturating_add(1);
        dl.updated_at = util::now_rfc3339();
        let _ = self.db.save_download(&dl);
        let _ = self.db.dequeue(&dl.id);
        let _ = self
            .db
            .log_event(Some(&dl.id), "failed", Some(&error.to_string()));
        self.emit_changed(&dl);
        if self.settings.read().notifications.enabled
            && self.settings.read().notifications.on_failed
        {
            self.send_notification(
                "failed",
                "Download failed".into(),
                format!("{}: {}", dl.filename, error),
            );
        }
    }

    fn set_torrent_seeding(&self, id: &str) {
        let Some(mut dl) = self.db.get_download(id).ok().flatten() else {
            return;
        };
        if dl.status != DownloadStatus::Downloading {
            return;
        }
        dl.status = DownloadStatus::Seeding;
        dl.updated_at = util::now_rfc3339();
        if let Some(progress) = self.torrent_progress.lock().get_mut(id) {
            progress.seeding = true;
        }
        let _ = self.db.save_download(&dl);
        let _ = self.db.log_event(Some(id), "seeding", None);
        self.emit_changed(&dl);
    }

    async fn finish_torrent(&self, id: &str, snapshot: &torrent::Snapshot) {
        self.torrent_progress.lock().remove(id);
        let handle = self.torrents.lock().remove(id);
        if let Some(handle) = handle {
            if let Some(session) = self.torrent_session.get().cloned() {
                let _ = session
                    .delete(TorrentIdOrHash::Hash(handle.info_hash()), false)
                    .await;
            }
        }
        let Ok(Some(mut dl)) = self.db.get_download(id) else {
            return;
        };
        if !matches!(
            dl.status,
            DownloadStatus::Downloading | DownloadStatus::Seeding
        ) {
            return;
        }
        dl.status = DownloadStatus::Completed;
        dl.downloaded_bytes = snapshot.downloaded.max(dl.downloaded_bytes);
        if snapshot.total > 0 {
            dl.total_bytes = snapshot.total;
        }
        dl.active_connections = 0;
        dl.error = None;
        dl.completed_at = Some(util::now_rfc3339());
        dl.updated_at = dl.completed_at.clone().unwrap_or_default();
        let _ = self.db.save_download(&dl);
        let _ = self.db.dequeue(id);
        let _ = self.db.log_event(
            Some(id),
            "completed",
            Some(&util::human_bytes(dl.total_bytes)),
        );
        self.emit_changed(&dl);
        if self.settings.read().notifications.enabled
            && self.settings.read().notifications.on_completed
        {
            self.send_notification("completed", "Download complete".into(), dl.filename.clone());
        }
    }

    async fn tick_torrents(&self, active: &mut Vec<ActiveProgress>) {
        let ids: Vec<String> = self.torrent_progress.lock().keys().cloned().collect();
        let settings = self.settings();
        for id in ids {
            let Some(handle) = self.torrents.lock().get(&id).cloned() else {
                continue;
            };
            let snapshot = torrent::snapshot(&handle);
            let seeding = self
                .torrent_progress
                .lock()
                .get(&id)
                .map(|progress| progress.seeding)
                .unwrap_or(false);
            if let Some(error) = snapshot.error.clone() {
                if !seeding {
                    if let Ok(Some(dl)) = self.db.get_download(&id) {
                        self.fail_torrent(dl, Error::Message(error));
                    }
                }
                continue;
            }
            if !seeding && snapshot.finished {
                let should_seed = settings.torrent_seed_after_complete
                    && settings.torrent_seed_ratio > 0.0
                    && snapshot.ratio < settings.torrent_seed_ratio;
                if should_seed {
                    self.set_torrent_seeding(&id);
                } else {
                    self.finish_torrent(&id, &snapshot).await;
                    continue;
                }
            } else if seeding
                && (!settings.torrent_seed_after_complete
                    || settings.torrent_seed_ratio <= 0.0
                    || snapshot.ratio >= settings.torrent_seed_ratio)
            {
                self.finish_torrent(&id, &snapshot).await;
                continue;
            }
            let progress = {
                let mut map = self.torrent_progress.lock();
                let Some(current) = map.get(&id) else {
                    continue;
                };
                let peak = current.peak.max(snapshot.download_speed);
                let progress = torrent::progress(&id, &snapshot, current.seeding, peak);
                map.insert(id.clone(), progress.clone());
                progress
            };
            active.push(progress);
        }
    }

    fn persist_torrent_progress(&self) {
        let progress: Vec<ActiveProgress> =
            self.torrent_progress.lock().values().cloned().collect();
        for active in progress {
            let Ok(Some(mut dl)) = self.db.get_download(&active.id) else {
                continue;
            };
            if !matches!(
                dl.status,
                DownloadStatus::Downloading | DownloadStatus::Seeding
            ) {
                continue;
            }
            dl.downloaded_bytes = active.downloaded;
            if active.total > 0 {
                dl.total_bytes = active.total;
            }
            dl.peak_speed = dl.peak_speed.max(active.peak.min(u64::MAX as f64) as u64);
            dl.active_connections = active.connections;
            let _ = self.db.save_download(&dl);
        }
    }

    pub fn pause(&self, id: &str) -> Result<()> {
        let handle = { self.inner.lock().tasks.get(id).cloned() };
        if let Some(h) = handle {
            h.intent.store(INTENT_PAUSE, Ordering::SeqCst);
            h.cancel.cancel();
            return Ok(());
        }
        let Some(mut dl) = self.db.get_download(id)? else {
            return Err(Error::NotFound);
        };
        if dl.kind == DownloadKind::Torrent {
            self.torrent_progress.lock().remove(id);
            if let Some(handle) = self.torrents.lock().get(id).cloned() {
                if let Some(session) = self.torrent_session.get().cloned() {
                    tokio::spawn(async move {
                        let _ = session.pause(&handle).await;
                    });
                }
            }
        }
        if dl.status.is_active() {
            dl.status = DownloadStatus::Paused;
            dl.active_connections = 0;
            dl.updated_at = util::now_rfc3339();
            self.db.save_download(&dl)?;
            self.db.log_event(Some(id), "paused", None)?;
            self.emit_changed(&dl);
        }
        Ok(())
    }

    pub fn pause_all(&self) -> Result<()> {
        for dl in self.db.list_downloads(Some("active"), None)? {
            self.pause(&dl.id)?;
        }
        Ok(())
    }

    pub fn resume(&self, id: &str) -> Result<()> {
        if self.inner.lock().tasks.contains_key(id) {
            return Ok(());
        }
        let Some(mut dl) = self.db.get_download(id)? else {
            return Err(Error::NotFound);
        };
        if !matches!(
            dl.status,
            DownloadStatus::Paused | DownloadStatus::Failed | DownloadStatus::Cancelled
        ) {
            return Ok(());
        }
        dl.status = DownloadStatus::Queued;
        dl.error = None;
        dl.active_connections = 0;
        dl.updated_at = util::now_rfc3339();
        self.db.save_download(&dl)?;
        self.db.enqueue(&dl.id)?;
        self.db.log_event(Some(id), "resumed", None)?;
        self.emit_changed(&dl);
        self.notify.notify_waiters();
        Ok(())
    }

    pub fn resume_all(&self) -> Result<()> {
        for dl in self.db.list_downloads(Some("active"), None)? {
            if matches!(dl.status, DownloadStatus::Paused | DownloadStatus::Failed) {
                self.resume(&dl.id)?;
            }
        }
        Ok(())
    }

    pub fn cancel(&self, id: &str) -> Result<()> {
        let handle = { self.inner.lock().tasks.get(id).cloned() };
        if let Some(h) = handle {
            h.intent.store(INTENT_CANCEL, Ordering::SeqCst);
            h.cancel.cancel();
            return Ok(());
        }
        let Some(mut dl) = self.db.get_download(id)? else {
            return Err(Error::NotFound);
        };
        self.db.delete_segments(id)?;
        self.db.dequeue(id)?;
        if dl.kind == DownloadKind::Torrent {
            self.torrent_progress.lock().remove(id);
            let handle = self.torrents.lock().remove(id);
            if let Some(handle) = handle {
                if let Some(session) = self.torrent_session.get().cloned() {
                    let lock = self.torrent_lock(id);
                    tokio::spawn(async move {
                        let _guard = lock.lock().await;
                        let _ = session
                            .delete(TorrentIdOrHash::Hash(handle.info_hash()), false)
                            .await;
                    });
                }
            }
        } else {
            let _ = remove_temp_files(&dl);
            dl.downloaded_bytes = 0;
        }
        dl.status = DownloadStatus::Cancelled;
        dl.active_connections = 0;
        dl.error = None;
        dl.updated_at = util::now_rfc3339();
        self.db.save_download(&dl)?;
        self.db.log_event(Some(id), "cancelled", None)?;
        self.emit_changed(&dl);
        Ok(())
    }

    pub async fn remove(&self, id: &str, delete_file: bool) -> Result<()> {
        let is_torrent = self
            .db
            .get_download(id)?
            .map(|dl| dl.kind == DownloadKind::Torrent)
            .unwrap_or(false);
        if is_torrent {
            let lock = self.torrent_lock(id);
            let _guard = lock.lock().await;
            self.torrent_progress.lock().remove(id);
            let handle = self.torrents.lock().remove(id);
            if let Some(handle) = handle {
                if let Some(session) = self.torrent_session.get().cloned() {
                    let _ = session
                        .delete(TorrentIdOrHash::Hash(handle.info_hash()), false)
                        .await;
                }
            }
            self.cancel(id)?;
        } else {
            self.cancel(id)?;
            for _ in 0..40 {
                if !self.inner.lock().tasks.contains_key(id) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
        let dl = self.db.get_download(id)?;
        if delete_file {
            if let Some(dl) = &dl {
                if let Some(path) = &dl.file_path {
                    let path = Path::new(path);
                    if path.exists() {
                        if path.is_dir() {
                            std::fs::remove_dir_all(path).map_err(|e| {
                                Error::Message(format!("could not delete {}: {e}", path.display()))
                            })?;
                        } else {
                            std::fs::remove_file(path).map_err(|e| {
                                Error::Message(format!("could not delete {}: {e}", path.display()))
                            })?;
                        }
                    }
                }
                remove_temp_files(dl)?;
            }
        }
        self.db.delete_download(id)?;
        self.db.log_event(Some(id), "removed", None)?;
        let _ = self
            .events
            .send(EngineEvent::Removed { id: id.to_string() });
        Ok(())
    }

    pub fn rename(&self, id: &str, new_name: &str) -> Result<Download> {
        let mut dl = self.db.get_download(id)?.ok_or(Error::NotFound)?;
        if dl.status != DownloadStatus::Completed {
            return Err(Error::Message(
                "only completed downloads can be renamed".into(),
            ));
        }
        let Some(file_path) = &dl.file_path else {
            return Err(Error::Message("this download has no file to rename".into()));
        };
        let old_path = PathBuf::from(file_path);
        if !old_path.exists() {
            return Err(Error::Message(format!(
                "file does not exist: {}",
                old_path.display()
            )));
        }

        let requested = new_name.trim();
        if requested.is_empty() {
            return Err(Error::Message("file name cannot be empty".into()));
        }
        let mut name = util::sanitize_filename(requested);
        let is_dir = old_path.is_dir();
        if !is_dir && Path::new(&name).extension().is_none() {
            if let Some(ext) = old_path.extension().and_then(|e| e.to_str()) {
                if !ext.is_empty() {
                    name = format!("{name}.{ext}");
                }
            }
        }

        let parent = old_path
            .parent()
            .ok_or_else(|| Error::Message("download has no parent folder".into()))?;
        let target = parent.join(&name);
        if target != old_path {
            if target.exists() {
                return Err(Error::Message(format!(
                    "a file named “{name}” already exists in this folder"
                )));
            }
            std::fs::rename(&old_path, &target).map_err(|e| {
                Error::Message(format!(
                    "could not rename {} to {}: {e}",
                    old_path.display(),
                    target.display()
                ))
            })?;
        }

        dl.filename = name;
        dl.file_path = Some(target.display().to_string());
        dl.updated_at = util::now_rfc3339();
        self.db.save_download(&dl)?;
        self.db.log_event(Some(id), "renamed", Some(&dl.filename))?;
        self.emit_changed(&dl);
        Ok(dl)
    }

    pub fn retry(&self, id: &str) -> Result<()> {
        let Some(mut dl) = self.db.get_download(id)? else {
            return Err(Error::NotFound);
        };
        if dl.status == DownloadStatus::Downloading {
            return Ok(());
        }
        dl.status = DownloadStatus::Queued;
        dl.error = None;
        dl.retry_count = 0;
        dl.updated_at = util::now_rfc3339();
        self.db.save_download(&dl)?;
        self.db.enqueue(id)?;
        self.emit_changed(&dl);
        self.notify.notify_waiters();
        Ok(())
    }

    pub fn set_priority(&self, id: &str, priority: i32) -> Result<()> {
        self.db.set_priority(id, priority)?;
        if let Some(dl) = self.db.get_download(id)? {
            self.emit_changed(&dl);
        }
        Ok(())
    }

    pub fn set_speed_limit(&self, id: &str, limit: Option<u64>) -> Result<()> {
        let normalized = limit.filter(|v| *v > 0);
        self.db.set_speed_limit(id, normalized)?;
        if let Some(handle) = { self.inner.lock().tasks.get(id).cloned() } {
            handle.local.set_rate(normalized.unwrap_or(0));
        }
        if let Some(dl) = self.db.get_download(id)? {
            self.emit_changed(&dl);
        }
        Ok(())
    }

    pub fn recheck(&self, id: &str) -> Result<(String, Option<bool>)> {
        let dl = self.db.get_download(id)?.ok_or(Error::NotFound)?;
        let path = dl
            .file_path
            .clone()
            .ok_or_else(|| Error::Message("file is not ready".into()))?;
        let algo = dl
            .checksum_algorithm
            .clone()
            .unwrap_or_else(|| "sha256".into());
        let actual = http::hash_file(Path::new(&path), &algo)?;
        let mut updated = dl.clone();
        updated.checksum_actual = Some(actual.clone());
        let matches = updated
            .checksum_expected
            .as_ref()
            .map(|expected| expected.eq_ignore_ascii_case(&actual));
        self.db.save_download(&updated)?;
        self.db
            .log_event(Some(id), "integrity-check", Some(&actual))?;
        self.emit_changed(&updated);
        Ok((actual, matches))
    }

    pub fn recheck_expected(&self, id: &str) -> Result<String> {
        self.recheck(id).map(|(actual, _)| actual)
    }

    pub fn info(&self) -> Result<SystemInfo> {
        let (completed, active, failed, total_files, total_bytes) = self.db.counts()?;
        let settings = self.settings();
        let free = util::free_space(Path::new(&settings.download_dir));
        let ff = self.ffmpeg();
        let yt = self.ytdlp();
        Ok(SystemInfo {
            version: self.cfg.version.clone(),
            download_dir: settings.download_dir.clone(),
            free_space: free,
            total_downloaded: total_bytes,
            completed_count: completed,
            active_count: active,
            failed_count: failed,
            total_files,
            ffmpeg_available: ff.is_some(),
            ffmpeg_path: ff.map(|f| f.path.to_string_lossy().to_string()),
            ytdlp_available: yt.is_some(),
            ytdlp_path: yt.map(|y| y.path.to_string_lossy().to_string()),
            platform: std::env::consts::OS.to_string(),
        })
    }

    pub fn refresh_tools(&self) {
        *self.ffmpeg_cache.lock() = None;
        *self.ytdlp_cache.lock() = None;
    }

    pub fn tools_status(&self) -> ToolsStatus {
        let ffmpeg = self.ffmpeg().map(|f| (f.path, f.version));
        let yt_dlp = self.ytdlp().map(|y| (y.path, y.version));
        tools::status(ffmpeg, yt_dlp)
    }

    pub fn ffmpeg(&self) -> Option<Ffmpeg> {
        let mut cache = self.ffmpeg_cache.lock();
        if cache.is_none() {
            let mut dirs = Vec::new();
            if let Some(dir) = &self.cfg.exe_dir {
                dirs.push(dir.clone());
                dirs.push(dir.join("ffmpeg"));
                dirs.push(dir.join("resources"));
            }
            *cache = Some(ffmpeg::find(&dirs));
        }
        cache.clone().flatten()
    }

    pub fn ytdlp(&self) -> Option<YtDlp> {
        let mut cache = self.ytdlp_cache.lock();
        if cache.is_none() {
            let mut dirs = Vec::new();
            if let Some(dir) = &self.cfg.exe_dir {
                dirs.push(dir.clone());
                dirs.push(dir.join("resources"));
                dirs.push(dir.join("binaries"));
            }
            *cache = Some(site::find(&dirs));
        }
        cache.clone().flatten()
    }

    pub fn add_detected(&self, mut media: DetectedMedia) {
        if media.id.trim().is_empty() {
            use sha2::Digest;
            let mut h = sha2::Sha256::new();
            h.update(media.url.as_bytes());
            media.id = format!("{:x}", h.finalize())[..16].to_string();
        }
        let mut map = self.detected.lock();
        map.insert(media.url.clone(), media.clone());
        while map.len() > 300 {
            if let Some(oldest) = map
                .iter()
                .min_by_key(|(_, m)| m.detected_at.clone())
                .map(|(k, _)| k.clone())
            {
                map.remove(&oldest);
            } else {
                break;
            }
        }
        drop(map);
        let _ = self.events.send(EngineEvent::Media { media });
    }

    pub fn detected_media(&self) -> Vec<DetectedMedia> {
        let mut items: Vec<DetectedMedia> = self.detected.lock().values().cloned().collect();
        items.sort_by(|a, b| b.detected_at.cmp(&a.detected_at));
        items
    }

    pub fn remove_detected(&self, url: &str) {
        self.detected.lock().remove(url);
        let _ = self.events.send(EngineEvent::MediaRemoved {
            url: url.to_string(),
        });
    }

    pub fn clear_detected(&self) {
        let urls: Vec<String> = self.detected.lock().keys().cloned().collect();
        self.detected.lock().clear();
        for url in urls {
            let _ = self.events.send(EngineEvent::MediaRemoved { url });
        }
    }

    pub async fn probe_media(
        &self,
        url: &str,
        title: Option<String>,
        page: Option<String>,
        ctx: RequestContext,
    ) -> Result<MediaProbe> {
        let settings = self.settings();
        if site::is_supported_page(url) {
            let tool = self
                .ytdlp()
                .ok_or_else(|| Error::Message("yt-dlp is not available".into()))?;
            return site::probe(&tool, url, &settings, &ctx, self.ffmpeg().is_some()).await;
        }
        let client = self.client();
        let file_probe =
            media::probe(&client, url, &ctx, &settings.user_agent, title, page).await?;
        if is_html_probe(&file_probe) && site::is_page_url(url) {
            if let Some(tool) = self.ytdlp() {
                match site::probe(&tool, url, &settings, &ctx, self.ffmpeg().is_some()).await {
                    Ok(probe) => return Ok(probe),
                    Err(e) => tracing::debug!("yt-dlp page fallback failed for {url}: {e}"),
                }
            }
        }
        Ok(file_probe)
    }

    pub async fn convert_file(
        &self,
        input: &str,
        output: &str,
        format: &str,
        kind: &str,
        bitrate: Option<u32>,
        quality: Option<u8>,
    ) -> Result<String> {
        let ff = self
            .ffmpeg()
            .ok_or_else(|| Error::Message("FFmpeg is not available".into()))?;
        let input = PathBuf::from(input);
        let output = PathBuf::from(output);
        if let Some(parent) = output.parent() {
            util::ensure_dir(parent)?;
        }
        match kind {
            "extract-audio" => {
                ffmpeg::extract_audio(&ff.path, &input, &output, format, bitrate.unwrap_or(192))
                    .await?
            }
            "convert" => {
                ffmpeg::convert_video(&ff.path, &input, &output, format, quality.unwrap_or(60))
                    .await?
            }
            "remux" => ffmpeg::remux_mp4(&ff.path, &input, &output).await?,
            other => return Err(Error::Message(format!("unknown media action '{other}'"))),
        }
        Ok(output.to_string_lossy().to_string())
    }

    pub async fn merge_media(&self, video: &str, audio: &str, output: &str) -> Result<String> {
        let ff = self
            .ffmpeg()
            .ok_or_else(|| Error::Message("FFmpeg is not available".into()))?;
        let output = PathBuf::from(output);
        if let Some(parent) = output.parent() {
            util::ensure_dir(parent)?;
        }
        ffmpeg::merge(Path::new(video), Path::new(audio), &output, &ff.path).await?;
        Ok(output.to_string_lossy().to_string())
    }

    fn emit_changed(&self, dl: &Download) {
        let _ = self.events.send(EngineEvent::Changed {
            download: dl.clone(),
        });
    }

    fn flush_progress(&self) {
        let entries: Vec<(String, TaskHandle)> = {
            let inner = self.inner.lock();
            inner
                .tasks
                .iter()
                .map(|(id, h)| (id.clone(), h.clone()))
                .collect()
        };
        for (id, handle) in entries {
            let downloaded = handle.progress.downloaded.load(Ordering::Relaxed);
            let total = handle.progress.total.load(Ordering::Relaxed);
            let active = handle.progress.active_connections.load(Ordering::Relaxed);
            let peak = handle.meter.peak().min(u64::MAX as f64) as u64;
            let _ = self
                .db
                .update_progress(&id, downloaded, total, active, peak);
            if let Ok(segments) = {
                let guard = handle.segments.lock();
                Ok::<Vec<Segment>, ()>(guard.clone())
            } {
                for seg in segments {
                    let _ = self.db.save_segment(&seg);
                }
            }
        }
    }

    async fn scheduler_tick(self: &Arc<Self>) {
        let Ok(tasks) = self.db.list_scheduler() else {
            return;
        };
        let now = chrono::Local::now();
        let mut updates: Vec<SchedulerTask> = Vec::new();
        for mut task in tasks {
            if !task.enabled {
                continue;
            }
            let previous = self.inner.lock().scheduler_state.get(&task.id).copied();
            let tick = sched::evaluate(&task, now, previous);
            if let Some(inside) = tick.inside_window {
                let changed = previous != Some(inside);
                self.inner
                    .lock()
                    .scheduler_state
                    .insert(task.id.clone(), inside);
                if changed {
                    task.last_run = Some(now.to_rfc3339());
                }
            }
            if tick.next_run.is_some() && tick.next_run != task.next_run {
                task.next_run = tick.next_run.clone();
            }
            for action in &tick.actions {
                match action {
                    Action::StartAll(ids) => {
                        if ids.is_empty() {
                            let _ = self.resume_all();
                        } else {
                            for id in ids {
                                let _ = self.resume(id.as_str());
                            }
                        }
                        if self.settings.read().notifications.on_scheduled {
                            self.send_notification(
                                "scheduled",
                                "FDMX schedule".into(),
                                format!("{}: downloads started.", task.name),
                            );
                        }
                        task.last_run = Some(now.to_rfc3339());
                    }
                    Action::PauseAll => {
                        let _ = self.pause_all();
                        task.last_run = Some(now.to_rfc3339());
                    }
                    Action::SetSpeedLimit(limit) => {
                        self.global.set_rate(*limit);
                        task.last_run = Some(now.to_rfc3339());
                    }
                }
            }
            if tick.next_run.is_some() || !tick.actions.is_empty() || task.last_run.is_some() {
                updates.push(task);
            }
        }
        for task in updates {
            let _ = self.db.upsert_scheduler(&task);
        }
    }

    pub fn send_notification(&self, kind: &str, title: String, body: String) {
        let _ = self.events.send(EngineEvent::Notification {
            kind: kind.to_string(),
            title,
            body,
        });
    }

    pub fn emit_media_list_changed(&self) {
        for media in self.detected_media() {
            let _ = self.events.send(EngineEvent::Media { media });
        }
    }
}

fn is_html_probe(probe: &MediaProbe) -> bool {
    probe.kind == "file"
        && probe.variants.iter().any(|v| {
            matches!(
                v.container
                    .as_deref()
                    .map(str::to_ascii_lowercase)
                    .as_deref(),
                Some("html" | "htm" | "xhtml")
            )
        })
}

fn strip_duplicate_suffix(stem: &str) -> &str {
    let trimmed = stem.trim();
    if let Some(inner) = trimmed.strip_suffix(')') {
        if let Some(open) = inner.rfind(" (") {
            let counter = &inner[open + 2..];
            if !counter.is_empty() && counter.chars().all(|c| c.is_ascii_digit()) {
                return inner[..open].trim_end();
            }
        }
    }
    trimmed
}

fn filename_has_placeholder_stem(name: &str) -> bool {
    let stem = Path::new(name.trim())
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("");
    let base = strip_duplicate_suffix(stem).to_ascii_lowercase();
    matches!(
        base.as_str(),
        "download" | "file" | "get" | "setup" | "videoplayback"
    )
}

fn filename_is_weak(name: &str) -> bool {
    !util::has_usable_extension(name) || filename_has_placeholder_stem(name)
}

fn filename_expects_html(name: &str) -> bool {
    matches!(util::extension_of(name).as_str(), "html" | "htm" | "xhtml")
}

fn diagnostic_error(error: &Error) -> String {
    match error {
        Error::Status { status, .. } => format!("HTTP {status}"),
        Error::Http(e) => {
            if e.is_timeout() {
                "network timeout".into()
            } else if e.is_connect() {
                "connection failed".into()
            } else {
                "network error".into()
            }
        }
        Error::InvalidUrl(_) => "invalid URL".into(),
        Error::Message(message) => message.clone(),
        Error::UnsupportedMedia(message) => format!("unsupported media: {message}"),
        Error::Io(e) => format!("I/O error: {}", e.kind()),
        Error::Truncated { got, expected } => {
            format!("stream ended early ({got} of {expected} bytes)")
        }
        Error::Retries { attempts, .. } => format!("all {attempts} retry attempts failed"),
        other => other.to_string(),
    }
}

fn filename_source(req: &AddDownloadRequest) -> String {
    let raw = req.filename_source.as_deref().unwrap_or("user").trim();
    if raw.is_empty() {
        "user".into()
    } else {
        raw.to_ascii_lowercase()
    }
}

fn request_context(req: &AddDownloadRequest, settings: &Settings) -> RequestContext {
    RequestContext {
        headers: req
            .headers
            .as_ref()
            .map(|h| h.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default(),
        cookies: req.cookies.clone(),
        user_agent: req
            .user_agent
            .clone()
            .or_else(|| Some(settings.user_agent.clone())),
        username: req.username.clone(),
        password: req.password.clone(),
        referer: req.referer.clone(),
        method: req.method.clone(),
        body: req.body.clone(),
        content_type: req.content_type.clone(),
    }
}

#[cfg(test)]
fn resolve_http_filename(
    existing: &str,
    probe_filename: Option<&str>,
    probe_mime: Option<&str>,
    probe_magic: Option<&str>,
    source: &str,
    title: Option<&str>,
) -> String {
    resolve_http_filename_with_final_url(
        existing,
        probe_filename,
        probe_mime,
        probe_magic,
        source,
        title,
        None,
    )
}

fn resolve_http_filename_with_final_url(
    existing: &str,
    probe_filename: Option<&str>,
    probe_mime: Option<&str>,
    probe_magic: Option<&str>,
    source: &str,
    title: Option<&str>,
    final_url: Option<&str>,
) -> String {
    let apply = |name: &str| {
        util::sanitize_filename(&util::apply_extension_with_magic(
            name,
            probe_mime,
            probe_magic,
        ))
    };
    let probed = probe_filename
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(util::sanitize_filename)
        .filter(|name| !name.is_empty());

    if source.eq_ignore_ascii_case("user") && !existing.trim().is_empty() {
        return apply(existing);
    }
    if let Some(name) = probed {
        return apply(&name);
    }

    let url_name = final_url
        .and_then(util::filename_from_url_path)
        .filter(|name| !filename_has_placeholder_stem(name));
    let title_name = title
        .map(str::trim)
        .filter(|title| title.len() >= 2)
        .map(util::sanitize_filename)
        .filter(|title| !title.is_empty() && !filename_has_placeholder_stem(title));

    if source.eq_ignore_ascii_case("browser") || source.eq_ignore_ascii_case("anchor") {
        if !filename_is_weak(existing) {
            return apply(existing);
        }
        if let Some(name) = url_name {
            return apply(&name);
        }
        if let Some(title) = title_name {
            return apply(&title);
        }
        return apply(existing);
    }

    if let Some(name) = url_name {
        return apply(&name);
    }
    if let Some(title) = title_name {
        return apply(&title);
    }
    if !filename_is_weak(existing) {
        return apply(existing);
    }
    apply(existing)
}

fn remove_temp_files(dl: &Download) -> Result<()> {
    if let Some(temp) = &dl.temp_path {
        let path = Path::new(temp);
        if path.exists() {
            if path.is_dir() {
                std::fs::remove_dir_all(path).map_err(|e| {
                    Error::Message(format!("could not delete {}: {e}", path.display()))
                })?;
            } else {
                std::fs::remove_file(path).map_err(|e| {
                    Error::Message(format!("could not delete {}: {e}", path.display()))
                })?;
            }
        }
        let parts = format!("{temp}.parts");
        let parts = Path::new(&parts);
        if parts.exists() {
            std::fs::remove_dir_all(parts).map_err(|e| {
                Error::Message(format!("could not delete {}: {e}", parts.display()))
            })?;
        }
    }
    Ok(())
}

async fn ticker_loop(engine: Arc<Engine>) {
    let mut ticks: u64 = 0;
    loop {
        tokio::time::sleep(SPEED_WINDOW).await;
        ticks += 1;
        let now = Instant::now();
        let mut active: Vec<ActiveProgress> = Vec::new();
        {
            let inner = engine.inner.lock();
            for (id, handle) in inner.tasks.iter() {
                if handle.cancel.is_cancelled() {
                    continue;
                }
                let downloaded = handle.progress.downloaded.load(Ordering::Relaxed);
                let total = handle.progress.total.load(Ordering::Relaxed);
                let speed = handle.meter.observe(downloaded, now);
                let average = handle
                    .meter
                    .average(downloaded.saturating_sub(handle.resumed_from));
                let peak = handle.meter.peak();
                let connections = handle.progress.active_connections.load(Ordering::Relaxed);
                let eta = if speed > 1024.0 && total > downloaded {
                    Some(((total - downloaded) as f64 / speed) as u64)
                } else {
                    None
                };
                active.push(ActiveProgress {
                    id: id.clone(),
                    downloaded,
                    total,
                    speed,
                    average,
                    peak,
                    connections,
                    eta,
                    segments_done: handle.progress.segments_done.load(Ordering::Relaxed),
                    segments_total: handle.progress.segments_total.load(Ordering::Relaxed),
                    uploaded: 0,
                    upload_speed: 0.0,
                    peers: 0,
                    seeders: 0,
                    ratio: 0.0,
                    torrent: false,
                    seeding: false,
                });
            }
        }
        engine.tick_torrents(&mut active).await;
        let total_speed: f64 = active.iter().map(|a| a.speed).sum();
        let total_downloaded: u64 = active.iter().map(|a| a.downloaded).sum();
        let ts = chrono::Local::now().timestamp_millis();
        {
            let mut inner = engine.inner.lock();
            inner.speed_history.push_back((ts, total_speed));
            while inner.speed_history.len() > 240 {
                inner.speed_history.pop_front();
            }
        }
        if !active.is_empty() || total_speed > 0.0 {
            let _ = engine.events.send(EngineEvent::Progress {
                batch: ProgressBatch {
                    active,
                    total_speed,
                    total_downloaded,
                    timestamp: ts,
                },
            });
        }
        if ticks % 4 == 0 {
            engine.flush_progress();
            engine.persist_torrent_progress();
        }
    }
}

async fn dispatch_loop(engine: Arc<Engine>) {
    loop {
        tokio::select! {
            _ = engine.notify.notified() => {}
            _ = tokio::time::sleep(Duration::from_millis(900)) => {}
        }
        if let Err(e) = dispatch(&engine) {
            tracing::warn!("dispatch error: {e}");
        }
    }
}

async fn scheduler_loop(engine: Arc<Engine>) {
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        engine.scheduler_tick().await;
    }
}

fn dispatch(engine: &Arc<Engine>) -> Result<()> {
    let limit = engine.settings.read().simultaneous_downloads.max(1) as usize;
    loop {
        let running = engine.inner.lock().tasks.len() + engine.torrent_running();
        if running >= limit {
            break;
        }
        let next = engine.db.next_queued(1)?;
        let Some(dl) = next.into_iter().next() else {
            break;
        };
        if engine.inner.lock().tasks.contains_key(&dl.id)
            || engine.torrent_progress.lock().contains_key(&dl.id)
        {
            break;
        }
        if torrent::is_torrent(&dl) {
            engine.start_torrent_task(dl);
        } else {
            start_task(engine, dl);
        }
    }
    Ok(())
}

fn start_task(engine: &Arc<Engine>, mut dl: Download) {
    let settings = engine.settings();
    let local_rate = dl.speed_limit.unwrap_or(settings.per_download_limit);
    let local = Arc::new(RateLimiter::new(local_rate));
    let resumed_from = dl.downloaded_bytes;
    let progress = Arc::new(LiveProgress::new(dl.total_bytes));
    progress.downloaded.store(resumed_from, Ordering::Relaxed);
    let meter = Arc::new(SpeedMeter::new());
    meter.reset(resumed_from);
    let segments = Arc::new(Mutex::new(Vec::new()));
    let handle = TaskHandle {
        cancel: CancellationToken::new(),
        intent: Arc::new(AtomicU8::new(INTENT_RUN)),
        meter,
        progress,
        segments,
        local,
        resumed_from,
    };
    engine
        .inner
        .lock()
        .tasks
        .insert(dl.id.clone(), handle.clone());

    let was_new = dl.started_at.is_none();
    dl.error = None;
    dl.status = DownloadStatus::Downloading;
    dl.active_connections = 0;
    dl.updated_at = util::now_rfc3339();
    if was_new {
        dl.started_at = Some(dl.updated_at.clone());
    }
    if let Err(e) = engine.db.save_download(&dl) {
        tracing::warn!("failed to persist download start: {e}");
    }
    let _ = engine.db.log_event(Some(&dl.id), "started", None);
    engine.emit_changed(&dl);
    if was_new && settings.notifications.enabled && settings.notifications.on_started {
        engine.send_notification("started", "Download started".into(), dl.filename.clone());
    }

    let engine_clone = engine.clone();
    let handle_clone = handle.clone();
    tokio::spawn(async move {
        let mut dl = dl;
        let result = execute(&engine_clone, &mut dl, &handle_clone).await;
        finalize(&engine_clone, dl, handle_clone, result);
        engine_clone.notify.notify_waiters();
    });
}

async fn execute(engine: &Arc<Engine>, dl: &mut Download, handle: &TaskHandle) -> Result<()> {
    let settings = engine.settings();
    let client = engine.client();
    let ctx = RequestContext::from_download(dl, &settings.user_agent);
    let result = match dl.kind {
        DownloadKind::Http => run_http(engine, dl, handle, &settings, &client, &ctx).await,
        DownloadKind::Hls | DownloadKind::Dash => {
            run_media(engine, dl, handle, &settings, &client, &ctx).await
        }
        DownloadKind::Site => {
            let tool = engine
                .ytdlp()
                .ok_or_else(|| Error::Message("yt-dlp is not available".into()))?;
            site::run(engine, dl, handle, &settings, &ctx, &tool).await
        }
        DownloadKind::Torrent => Err(Error::Message(
            "torrent downloads must use the torrent engine".into(),
        )),
    };
    if let Err(error) = &result {
        if !error.is_cancel() {
            engine.log_diagnostic(
                "download_failed",
                serde_json::json!({
                    "id": dl.id,
                    "kind": dl.kind.as_str(),
                    "url": crate::diagnostics::sanitize_url(&dl.url),
                    "finalUrl": dl.final_url.as_deref().map(crate::diagnostics::sanitize_url),
                    "filename": dl.filename,
                    "reason": diagnostic_error(error),
                }),
            );
        }
    }
    result
}

async fn run_http(
    engine: &Arc<Engine>,
    dl: &mut Download,
    handle: &TaskHandle,
    settings: &Settings,
    client: &reqwest::Client,
    ctx: &RequestContext,
) -> Result<()> {
    let is_post = ctx
        .method
        .as_deref()
        .is_some_and(|m| m.eq_ignore_ascii_case("POST"));
    if is_post {
        return run_http_post(engine, dl, handle, settings, client, ctx).await;
    }
    let probe = match http::probe(client, &dl.url, ctx, &settings.user_agent).await {
        Ok(probe) => probe,
        Err(error) => {
            engine.log_diagnostic(
                "http_probe_failed",
                serde_json::json!({
                    "url": crate::diagnostics::sanitize_url(&dl.url),
                    "method": "HEAD/GET",
                    "reason": diagnostic_error(&error),
                }),
            );
            return Err(error);
        }
    };
    if handle.cancel.is_cancelled() {
        return Err(segmented::cancel_error(&handle.intent));
    }
    engine.log_diagnostic(
        "http_probe",
        engine.probe_diagnostic(
            &dl.url,
            if probe.used_get { "GET" } else { "HEAD" },
            &probe,
            None,
        ),
    );
    if probe.looks_like_html() && !filename_expects_html(&dl.filename) {
        let message = "the server returned an HTML page instead of a file".to_string();
        engine.log_diagnostic(
            "http_rejected",
            engine.probe_diagnostic(
                &dl.url,
                if probe.used_get { "GET" } else { "HEAD" },
                &probe,
                Some(&message),
            ),
        );
        return Err(Error::Message(message));
    }

    dl.final_url = Some(probe.final_url.clone());
    if let Some(mime) = &probe.mime {
        dl.mime_type = Some(mime.clone());
    }
    let meta = dl.meta.clone().unwrap_or_else(|| serde_json::json!({}));
    let custom_filename = meta
        .get("customFilename")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let source = meta
        .get("filenameSource")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if custom_filename {
                "user".into()
            } else {
                "url".into()
            }
        });
    let initial_filename = dl.filename.clone();
    let candidate = resolve_http_filename_with_final_url(
        &dl.filename,
        probe.filename.as_deref(),
        probe.mime.as_deref(),
        probe.magic_extension(),
        &source,
        meta.get("title").and_then(|v| v.as_str()),
        Some(&probe.final_url),
    );
    if candidate != dl.filename {
        let dir = PathBuf::from(&dl.directory);
        let target = util::unique_path(&dir, &candidate);
        dl.filename = target
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string)
            .unwrap_or_else(|| candidate.clone());
        dl.file_path = Some(target.to_string_lossy().to_string());
        if settings.auto_categorize {
            dl.category = util::categorize(
                &util::extension_of(&dl.filename),
                &engine.custom_category_extensions(),
            );
        }
    }
    let head = probe.head.as_ref();
    engine.log_diagnostic(
        "http_filename",
        serde_json::json!({
            "url": crate::diagnostics::sanitize_url(&dl.url),
            "finalUrl": crate::diagnostics::sanitize_url(&probe.final_url),
            "source": source,
            "existingFilename": initial_filename,
            "browserFilename": initial_filename,
            "headFinalUrl": head.map(|head| crate::diagnostics::sanitize_url(&head.final_url)),
            "headContentDisposition": head.and_then(|head| head.content_disposition.clone()),
            "headFilename": head.and_then(|head| head.filename.clone()),
            "getFinalUrl": crate::diagnostics::sanitize_url(&probe.final_url),
            "getContentDisposition": probe.content_disposition,
            "getFilename": probe.filename,
            "urlPathFilename": util::filename_from_url_path(&probe.final_url),
            "title": meta.get("title").and_then(|v| v.as_str()),
            "candidate": candidate,
            "resolvedFilename": dl.filename,
        }),
    );

    let dir = PathBuf::from(&dl.directory);
    util::ensure_dir(&dir)?;

    let total = probe.total_bytes;
    let different_remote = dl
        .etag
        .as_deref()
        .zip(probe.etag.as_deref())
        .map(|(a, b)| a != b)
        .unwrap_or(false);
    if different_remote {
        tracing::info!(id = %dl.id, "remote file changed, restarting download");
        engine.db.delete_segments(&dl.id)?;
    }
    dl.etag = probe.etag.clone();
    dl.last_modified = probe.last_modified.clone();
    dl.resumable = probe.resumable;
    dl.total_bytes = total;
    handle.progress.set_total(total);

    let final_path = PathBuf::from(
        dl.file_path
            .clone()
            .unwrap_or_else(|| dir.join(&dl.filename).to_string_lossy().to_string()),
    );
    let temp_path = PathBuf::from(
        dl.temp_path
            .clone()
            .unwrap_or_else(|| format!("{}.fdmxpart", final_path.display())),
    );
    dl.temp_path = Some(temp_path.to_string_lossy().to_string());

    let already = engine.db.segments(&dl.id)?;
    let mut resumed: u64 = already.iter().map(|s| s.downloaded).sum();
    let temp_exists = temp_path.exists();
    if temp_exists {
        if let Ok(meta) = std::fs::metadata(&temp_path) {
            if meta.len() < resumed {
                resumed = 0;
            }
        }
    } else {
        resumed = 0;
    }

    if total > 0 {
        let needed = total.saturating_sub(resumed);
        let available = util::free_space(&dir);
        if available > 0 && available < needed + 32 * 1024 * 1024 {
            return Err(Error::InsufficientSpace {
                need: needed,
                available,
            });
        }
    }

    let connections = dl
        .max_connections
        .unwrap_or(settings.max_connections)
        .clamp(1, 32);

    if dl.resumable && total > 0 {
        let plan = plan_segments(total, connections);
        let ranges_match = already.len() == plan.len()
            && already
                .iter()
                .zip(plan.iter())
                .all(|(s, (start, end))| s.start == *start && s.end == *end);
        let use_resume = ranges_match && temp_exists && resumed > 0;
        let segs: Vec<Segment> = plan
            .iter()
            .enumerate()
            .map(|(i, (start, end))| Segment {
                id: 0,
                download_id: dl.id.clone(),
                idx: i as u32,
                start: *start,
                end: *end,
                downloaded: if use_resume {
                    already
                        .iter()
                        .find(|s| s.idx == i as u32)
                        .map(|s| s.downloaded.min(end - start + 1))
                        .unwrap_or(0)
                } else {
                    0
                },
                status: if use_resume {
                    "progress".into()
                } else {
                    "pending".into()
                },
            })
            .collect();
        let sum: u64 = segs.iter().map(|s| s.downloaded).sum();
        handle.progress.downloaded.store(sum, Ordering::Relaxed);
        handle.meter.reset(sum);
        *handle.segments.lock() = segs.clone();

        let file = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&temp_path)?;
        file.set_len(total)?;
        let file = Arc::new(file);

        if !use_resume {
            engine.db.delete_segments(&dl.id)?;
            for seg in &segs {
                engine.db.save_segment(seg)?;
            }
        }

        handle
            .progress
            .segments_total
            .store(segs.len() as u32, Ordering::Relaxed);
        handle.progress.segments_done.store(
            segs.iter().filter(|s| s.is_complete()).count() as u32,
            Ordering::Relaxed,
        );

        let tc = Arc::new(TransferContext {
            client: client.clone(),
            url: dl.url.clone(),
            ctx: ctx.clone(),
            default_ua: settings.user_agent.clone(),
            file: file.clone(),
            segments: handle.segments.clone(),
            progress: handle.progress.clone(),
            cancel: handle.cancel.clone(),
            intent: handle.intent.clone(),
            local: handle.local.clone(),
            global: engine.global.clone(),
            max_retries: settings.max_retries,
        });

        match segmented::download_segmented(tc).await {
            Ok(()) => {}
            Err(Error::NotResumable) if handle.progress.downloaded.load(Ordering::Relaxed) == 0 => {
                tracing::warn!(id = %dl.id, "server rejected range requests, falling back to single stream");
                dl.resumable = false;
                engine.db.delete_segments(&dl.id)?;
                file.set_len(0)?;
                single_stream_http(engine, dl, handle, settings, client, ctx, &temp_path, total)
                    .await?;
            }
            Err(e) => return Err(e),
        }
    } else {
        single_stream_http(engine, dl, handle, settings, client, ctx, &temp_path, total).await?;
    }

    if handle.cancel.is_cancelled() {
        return Err(segmented::cancel_error(&handle.intent));
    }

    let file_len = std::fs::metadata(&temp_path).map(|m| m.len()).unwrap_or(0);
    if total > 0 && file_len != total {
        return Err(Error::Truncated {
            got: file_len,
            expected: total,
        });
    }
    if total == 0 {
        dl.total_bytes = file_len;
    }
    handle
        .progress
        .downloaded
        .store(file_len, Ordering::Relaxed);

    verify_checksum(dl, &temp_path).await?;

    let final_path = util::unique_path(&dir, &dl.filename);
    std::fs::rename(&temp_path, &final_path)?;
    if let Some(name) = final_path.file_name().and_then(|name| name.to_str()) {
        dl.filename = name.to_string();
    }
    dl.file_path = Some(final_path.to_string_lossy().to_string());
    dl.temp_path = None;
    dl.total_bytes = file_len;
    dl.downloaded_bytes = file_len;
    Ok(())
}

async fn run_http_post(
    _engine: &Arc<Engine>,
    dl: &mut Download,
    handle: &TaskHandle,
    settings: &Settings,
    client: &reqwest::Client,
    ctx: &RequestContext,
) -> Result<()> {
    use tokio::io::AsyncWriteExt;
    let dir = PathBuf::from(&dl.directory);
    util::ensure_dir(&dir)?;
    let final_target = dl
        .file_path
        .clone()
        .map(PathBuf::from)
        .unwrap_or_else(|| dir.join(&dl.filename));
    let temp_path = dl
        .temp_path
        .clone()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("{}.fdmxpart", final_target.display())));
    if let Some(parent) = temp_path.parent() {
        util::ensure_dir(parent)?;
    }
    handle.progress.downloaded.store(0, Ordering::Relaxed);
    handle.progress.set_total(dl.total_bytes);
    handle.meter.reset(0);
    handle
        .progress
        .active_connections
        .store(1, Ordering::Relaxed);
    handle.progress.segments_total.store(1, Ordering::Relaxed);
    handle.progress.segments_done.store(0, Ordering::Relaxed);
    *handle.segments.lock() = vec![Segment {
        id: 0,
        download_id: dl.id.clone(),
        idx: 0,
        start: 0,
        end: dl.total_bytes.saturating_sub(1),
        downloaded: 0,
        status: "progress".into(),
    }];
    let mut attempt = 0u32;
    let resp = loop {
        if handle.cancel.is_cancelled() {
            return Err(segmented::cancel_error(&handle.intent));
        }
        match http::send_post(client, &dl.url, ctx, &settings.user_agent)
            .send()
            .await
        {
            Ok(resp) => break resp,
            Err(e) => {
                let error = Error::from(e);
                attempt += 1;
                if attempt > settings.max_retries || !error.is_transient() {
                    return Err(error);
                }
                tokio::time::sleep(Duration::from_millis(300 * attempt as u64)).await;
            }
        }
    };
    let status = resp.status();
    if !status.is_success() {
        return Err(Error::Status {
            status: status.as_u16(),
            url: dl.url.clone(),
        });
    }
    dl.final_url = Some(resp.url().to_string());
    let mime = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    if let Some(mime) = &mime {
        dl.mime_type = Some(mime.clone());
    }
    let disposition = resp
        .headers()
        .get(reqwest::header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .and_then(util::parse_content_disposition);
    let meta = dl.meta.clone().unwrap_or_else(|| serde_json::json!({}));
    let source = meta
        .get("filenameSource")
        .and_then(|v| v.as_str())
        .unwrap_or("url");
    if http::is_html_mime(mime.as_deref()) && !filename_expects_html(&dl.filename) {
        let message = "the server returned an HTML page instead of a file".to_string();
        _engine.log_diagnostic(
            "http_post_rejected",
            serde_json::json!({
                "url": crate::diagnostics::sanitize_url(&dl.url),
                "finalUrl": dl.final_url.as_deref().map(crate::diagnostics::sanitize_url),
                "method": "POST",
                "status": status.as_u16(),
                "contentType": mime,
                "reason": message,
            }),
        );
        return Err(Error::Message(message));
    }
    if let Some(len) = resp
        .headers()
        .get(reqwest::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
    {
        dl.total_bytes = len;
        handle.progress.set_total(len);
        if let Some(seg) = handle.segments.lock().first_mut() {
            seg.end = len.saturating_sub(1);
        }
    }
    let mut file = tokio::fs::File::create(&temp_path).await?;
    let mut stream = resp.bytes_stream();
    let mut downloaded = 0u64;
    let mut first_chunk: Option<Vec<u8>> = None;
    while let Some(chunk) = stream.next().await {
        if handle.cancel.is_cancelled() {
            handle
                .progress
                .active_connections
                .store(0, Ordering::Relaxed);
            return Err(segmented::cancel_error(&handle.intent));
        }
        let chunk = chunk.map_err(Error::from)?;
        if chunk.is_empty() {
            continue;
        }
        if first_chunk.is_none() {
            first_chunk = Some(chunk.to_vec());
        }
        file.write_all(&chunk).await?;
        downloaded += chunk.len() as u64;
        handle.progress.add(chunk.len() as u64);
        handle.meter.observe(downloaded, Instant::now());
        if let Some(seg) = handle.segments.lock().first_mut() {
            seg.downloaded = downloaded;
        }
    }
    file.flush().await?;
    drop(file);
    if handle.cancel.is_cancelled() {
        handle
            .progress
            .active_connections
            .store(0, Ordering::Relaxed);
        return Err(segmented::cancel_error(&handle.intent));
    }
    if downloaded == 0 {
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(Error::Message("the server returned an empty file".into()));
    }
    if let Some(first) = first_chunk.as_deref() {
        if http::looks_like_html(first) && !filename_expects_html(&dl.filename) {
            let message = "the server returned an HTML page instead of a file".to_string();
            let _ = tokio::fs::remove_file(&temp_path).await;
            _engine.log_diagnostic(
                "http_post_rejected",
                serde_json::json!({
                    "url": crate::diagnostics::sanitize_url(&dl.url),
                    "finalUrl": dl.final_url.as_deref().map(crate::diagnostics::sanitize_url),
                    "method": "POST",
                    "status": status.as_u16(),
                    "contentType": mime,
                    "reason": message,
                }),
            );
            return Err(Error::Message(message));
        }
    }
    let magic_ext = first_chunk.as_deref().and_then(util::extension_for_magic);
    let initial_filename = dl.filename.clone();
    let candidate = resolve_http_filename_with_final_url(
        &dl.filename,
        disposition.as_deref(),
        mime.as_deref(),
        magic_ext,
        source,
        meta.get("title").and_then(|v| v.as_str()),
        dl.final_url.as_deref(),
    );
    if candidate != dl.filename {
        dl.filename = candidate.clone();
        if settings.auto_categorize {
            dl.category = util::categorize(
                &util::extension_of(&dl.filename),
                &_engine.custom_category_extensions(),
            );
        }
    }
    _engine.log_diagnostic(
        "http_post_filename",
        serde_json::json!({
            "url": crate::diagnostics::sanitize_url(&dl.url),
            "finalUrl": dl.final_url.as_deref().map(crate::diagnostics::sanitize_url),
            "source": source,
            "existingFilename": initial_filename,
            "contentDisposition": disposition,
            "contentType": mime,
            "urlPathFilename": dl.final_url.as_deref().and_then(util::filename_from_url_path),
            "title": meta.get("title").and_then(|v| v.as_str()),
            "candidate": candidate,
            "resolvedFilename": dl.filename,
        }),
    );
    handle
        .progress
        .active_connections
        .store(0, Ordering::Relaxed);
    handle.progress.segments_done.store(1, Ordering::Relaxed);
    let file_len = std::fs::metadata(&temp_path)?.len();
    verify_checksum(dl, &temp_path).await?;
    let final_path = util::unique_path(&dir, &dl.filename);
    std::fs::rename(&temp_path, &final_path)?;
    if let Some(name) = final_path.file_name().and_then(|n| n.to_str()) {
        dl.filename = name.to_string();
    }
    dl.file_path = Some(final_path.to_string_lossy().to_string());
    dl.temp_path = None;
    dl.total_bytes = file_len;
    dl.downloaded_bytes = file_len;
    dl.resumable = false;
    Ok(())
}

async fn single_stream_http(
    engine: &Arc<Engine>,
    dl: &mut Download,
    handle: &TaskHandle,
    settings: &Settings,
    client: &reqwest::Client,
    ctx: &RequestContext,
    temp_path: &Path,
    total: u64,
) -> Result<()> {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(true)
        .open(temp_path)?;
    handle.progress.downloaded.store(0, Ordering::Relaxed);
    handle.meter.reset(0);
    let seg = Segment {
        id: 0,
        download_id: dl.id.clone(),
        idx: 0,
        start: 0,
        end: if total > 0 {
            total - 1
        } else {
            crate::media::hls::UNKNOWN_END
        },
        downloaded: 0,
        status: "progress".into(),
    };
    *handle.segments.lock() = vec![seg];
    handle.progress.segments_total.store(1, Ordering::Relaxed);
    let tc = Arc::new(TransferContext {
        client: client.clone(),
        url: dl.url.clone(),
        ctx: ctx.clone(),
        default_ua: settings.user_agent.clone(),
        file: Arc::new(file),
        segments: handle.segments.clone(),
        progress: handle.progress.clone(),
        cancel: handle.cancel.clone(),
        intent: handle.intent.clone(),
        local: handle.local.clone(),
        global: engine.global.clone(),
        max_retries: settings.max_retries,
    });
    segmented::download_single_stream(tc).await?;
    Ok(())
}

async fn run_media(
    engine: &Arc<Engine>,
    dl: &mut Download,
    handle: &TaskHandle,
    settings: &Settings,
    client: &reqwest::Client,
    ctx: &RequestContext,
) -> Result<()> {
    let meta = dl.meta.clone().unwrap_or_else(|| serde_json::json!({}));
    let manifest_url = meta
        .get("mediaUrl")
        .and_then(|v| v.as_str())
        .unwrap_or(&dl.url)
        .to_string();
    let variant_id = meta
        .get("variantId")
        .and_then(|v| v.as_str())
        .unwrap_or("v0")
        .to_string();
    let kind = dl.kind.as_str();
    let plan = media::resolve_plan(
        client,
        kind,
        &manifest_url,
        &variant_id,
        ctx,
        &settings.user_agent,
    )
    .await?;
    if handle.cancel.is_cancelled() {
        return Err(segmented::cancel_error(&handle.intent));
    }

    let dir = PathBuf::from(&dl.directory);
    util::ensure_dir(&dir)?;
    let stem = Path::new(&dl.filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| util::sanitize_filename(s))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "video".into());
    let ext = plan.container.clone();
    dl.filename = format!("{stem}.{ext}");
    dl.category = if settings.auto_categorize {
        util::categorize(&ext, &engine.custom_category_extensions())
    } else {
        dl.category.clone()
    };
    if let Ok(books) = engine.db.list_categories() {
        if let Some(cat) = books.iter().find(|c| c.name == dl.category) {
            if let Some(custom_dir) = &cat.directory {
                if std::path::Path::new(custom_dir).is_absolute() {
                    dl.directory = custom_dir.clone();
                }
            }
        }
    }
    let dir = PathBuf::from(&dl.directory);
    util::ensure_dir(&dir)?;
    let final_path = util::unique_path(&dir, &dl.filename);
    let temp_path = PathBuf::from(format!("{}.fdmxpart", final_path.display()));
    dl.file_path = Some(final_path.to_string_lossy().to_string());
    dl.temp_path = Some(temp_path.to_string_lossy().to_string());
    dl.total_bytes = 0;
    handle.progress.set_total(0);
    handle.progress.downloaded.store(0, Ordering::Relaxed);
    handle
        .progress
        .segments_total
        .store(plan.parts.len() as u32, Ordering::Relaxed);
    handle.progress.segments_done.store(0, Ordering::Relaxed);

    let parts_dir = PathBuf::from(format!("{}.parts", temp_path.display()));
    let mctx = MediaDownloadContext {
        client: client.clone(),
        ctx: ctx.clone(),
        default_ua: settings.user_agent.clone(),
        temp_path: temp_path.clone(),
        parts_dir,
        progress: handle.progress.clone(),
        cancel: handle.cancel.clone(),
        intent: handle.intent.clone(),
        local: handle.local.clone(),
        global: engine.global.clone(),
        max_retries: settings.max_retries,
    };
    if let Err(e) = tokio::select! {
        res = media_dl::download_media(&mctx, &plan) => res,
        _ = handle.cancel.cancelled() => Err(segmented::cancel_error(&handle.intent)),
    } {
        return Err(e);
    }

    let total = std::fs::metadata(&temp_path)?.len();
    dl.total_bytes = total;
    handle.progress.set_total(total);
    handle.progress.downloaded.store(total, Ordering::Relaxed);
    verify_checksum(dl, &temp_path).await?;

    let mut final_source = temp_path.clone();
    let mut final_ext = ext.clone();
    if settings.auto_remux && ext == "ts" {
        if let Some(ff) = engine.ffmpeg() {
            let remux_target = util::unique_path(&dir, &format!("{stem}.mp4"));
            match ffmpeg::remux_mp4(&ff.path, &temp_path, &remux_target).await {
                Ok(()) => {
                    let _ = std::fs::remove_file(&temp_path);
                    final_source = remux_target;
                    final_ext = "mp4".into();
                }
                Err(e) => {
                    tracing::warn!("auto-remux failed, keeping TS file: {e}");
                }
            }
        }
    }

    if final_ext != ext {
        dl.filename = format!("{stem}.{final_ext}");
        dl.category = util::categorize(&final_ext, &engine.custom_category_extensions());
    }
    let target = if final_source == temp_path {
        let target = util::unique_path(&dir, &dl.filename);
        std::fs::rename(&final_source, &target)?;
        target
    } else {
        final_source
    };
    dl.filename = target
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or(&dl.filename)
        .to_string();
    dl.file_path = Some(target.to_string_lossy().to_string());
    dl.temp_path = None;
    dl.downloaded_bytes = total;
    Ok(())
}

async fn verify_checksum(dl: &mut Download, path: &Path) -> Result<()> {
    let (Some(algo), Some(expected)) =
        (dl.checksum_algorithm.clone(), dl.checksum_expected.clone())
    else {
        return Ok(());
    };
    let path = path.to_path_buf();
    let actual = tokio::task::spawn_blocking(move || http::hash_file(&path, &algo))
        .await
        .map_err(Error::from)??;
    dl.checksum_actual = Some(actual.clone());
    if !actual.eq_ignore_ascii_case(&expected) {
        return Err(Error::Checksum { expected, actual });
    }
    Ok(())
}

fn finalize(engine: &Arc<Engine>, mut dl: Download, handle: TaskHandle, result: Result<()>) {
    engine.inner.lock().tasks.remove(&dl.id);
    let segments = handle.segments.lock().clone();
    for seg in segments {
        let _ = engine.db.save_segment(&seg);
    }
    let downloaded = handle.progress.downloaded.load(Ordering::Relaxed);
    let total = handle.progress.total.load(Ordering::Relaxed);
    let peak = handle.meter.peak().min(u64::MAX as f64) as u64;
    dl.peak_speed = dl.peak_speed.max(peak);
    dl.downloaded_bytes = downloaded;
    if total > 0 {
        dl.total_bytes = total;
    }
    dl.active_connections = 0;
    dl.updated_at = util::now_rfc3339();
    let result = match result {
        Err(e) if !e.is_cancel() && handle.cancel.is_cancelled() => {
            Err(segmented::cancel_error(&handle.intent))
        }
        other => other,
    };

    match result {
        Ok(()) => {
            if let Some(path) = &dl.file_path {
                if let Ok(meta) = std::fs::metadata(path) {
                    dl.total_bytes = meta.len();
                    dl.downloaded_bytes = meta.len();
                }
            }
            dl.status = DownloadStatus::Completed;
            dl.completed_at = Some(dl.updated_at.clone());
            dl.error = None;
            dl.temp_path = None;
            engine.log_diagnostic(
                "download_saved",
                serde_json::json!({
                    "id": dl.id,
                    "url": crate::diagnostics::sanitize_url(&dl.url),
                    "finalUrl": dl.final_url.as_deref().map(crate::diagnostics::sanitize_url),
                    "filename": dl.filename,
                    "totalBytes": dl.total_bytes,
                }),
            );
            let _ = engine.db.save_download(&dl);
            let _ = engine.db.dequeue(&dl.id);
            let _ = engine.db.log_event(
                Some(&dl.id),
                "completed",
                Some(&util::human_bytes(dl.total_bytes)),
            );
            if engine.settings.read().notifications.enabled
                && engine.settings.read().notifications.on_completed
            {
                engine.send_notification(
                    "completed",
                    "Download complete".into(),
                    dl.filename.clone(),
                );
            }
        }
        Err(e) if matches!(e, Error::Paused) => {
            dl.status = DownloadStatus::Paused;
            let _ = engine.db.save_download(&dl);
            let _ = engine
                .db
                .log_event(Some(&dl.id), "paused", Some("interrupted"));
        }
        Err(e) if matches!(e, Error::Cancelled) => {
            let _ = remove_temp_files(&dl);
            dl.status = DownloadStatus::Cancelled;
            dl.downloaded_bytes = 0;
            dl.error = None;
            let _ = engine.db.delete_segments(&dl.id);
            let _ = engine.db.save_download(&dl);
            let _ = engine.db.dequeue(&dl.id);
            let _ = engine.db.log_event(Some(&dl.id), "cancelled", None);
        }
        Err(e) => {
            dl.status = DownloadStatus::Failed;
            dl.error = Some(e.to_string());
            dl.retry_count = dl.retry_count.saturating_add(1);
            let _ = engine.db.save_download(&dl);
            let _ = engine.db.dequeue(&dl.id);
            let _ = engine
                .db
                .log_event(Some(&dl.id), "failed", Some(&e.to_string()));
            if engine.settings.read().notifications.enabled
                && engine.settings.read().notifications.on_failed
            {
                engine.send_notification(
                    "failed",
                    "Download failed".into(),
                    format!("{}: {}", dl.filename, e),
                );
            }
        }
    }
    engine.emit_changed(&dl);
}

pub fn history_events(engine: &Engine, limit: usize) -> Result<Vec<HistoryEvent>> {
    engine.db.history(limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn completed_download(id: &str, file: &Path, temp: &Path) -> Download {
        let now = util::now_rfc3339();
        Download {
            id: id.into(),
            url: "https://example.com/video.mp4".into(),
            final_url: None,
            filename: "video.mp4".into(),
            directory: file.parent().unwrap().display().to_string(),
            file_path: Some(file.display().to_string()),
            temp_path: Some(temp.display().to_string()),
            category: "Videos".into(),
            kind: DownloadKind::Http,
            status: DownloadStatus::Completed,
            total_bytes: 4,
            downloaded_bytes: 4,
            resumable: false,
            connections: 1,
            active_connections: 0,
            priority: 0,
            speed_limit: None,
            max_connections: None,
            mime_type: Some("video/mp4".into()),
            etag: None,
            last_modified: None,
            checksum_algorithm: None,
            checksum_expected: None,
            checksum_actual: None,
            error: None,
            retry_count: 0,
            created_at: now.clone(),
            started_at: Some(now.clone()),
            completed_at: Some(now.clone()),
            updated_at: now,
            peak_speed: 0,
            meta: None,
        }
    }

    #[test]
    fn autostart_defaults_on_and_migrates_existing_settings_once() {
        let db = Arc::new(Db::open_in_memory().unwrap());
        let legacy = Settings {
            launch_on_startup: false,
            ..Default::default()
        };
        db.set_settings(&serde_json::to_string(&legacy).unwrap())
            .unwrap();

        let engine = Engine::new(
            db.clone(),
            EngineConfig {
                version: "test".into(),
                exe_dir: None,
            },
        )
        .unwrap();
        assert!(engine.settings().launch_on_startup);
        assert!(db.get_app_flag("autostart_default_130").unwrap());

        let opt_out = Settings {
            launch_on_startup: false,
            ..Default::default()
        };
        db.set_settings(&serde_json::to_string(&opt_out).unwrap())
            .unwrap();
        let reopened = Engine::new(
            db,
            EngineConfig {
                version: "test".into(),
                exe_dir: None,
            },
        )
        .unwrap();
        assert!(!reopened.settings().launch_on_startup);
    }

    #[tokio::test]
    async fn remove_deletes_file_and_record() {
        let dir = std::env::temp_dir().join(format!(
            "fdmx-remove-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(dir.join("temp")).unwrap();
        let file = dir.join("video.mp4");
        let temp = dir.join("temp");
        std::fs::write(&file, b"test").unwrap();
        std::fs::write(temp.join("part"), b"part").unwrap();

        let db = Arc::new(Db::open_in_memory().unwrap());
        let engine = Engine::new(
            db.clone(),
            EngineConfig {
                version: "test".into(),
                exe_dir: None,
            },
        )
        .unwrap();
        let dl = completed_download("remove-test", &file, &temp);
        db.save_download(&dl).unwrap();

        engine.remove(&dl.id, true).await.unwrap();

        assert!(!file.exists());
        assert!(!temp.exists());
        assert!(db.get_download(&dl.id).unwrap().is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rename_moves_file_and_updates_record() {
        let dir = std::env::temp_dir().join(format!(
            "fdmx-rename-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("video.mp4");
        std::fs::write(&file, b"test").unwrap();

        let db = Arc::new(Db::open_in_memory().unwrap());
        let engine = Engine::new(
            db.clone(),
            EngineConfig {
                version: "test".into(),
                exe_dir: None,
            },
        )
        .unwrap();
        let dl = completed_download("rename-test", &file, &dir.join("temp"));
        db.save_download(&dl).unwrap();

        let renamed = engine.rename(&dl.id, "renamed").unwrap();

        assert_eq!(renamed.filename, "renamed.mp4");
        assert!(!file.exists());
        let target = dir.join("renamed.mp4");
        assert!(target.exists());
        let stored = db.get_download(&dl.id).unwrap().unwrap();
        assert_eq!(stored.filename, "renamed.mp4");
        assert_eq!(stored.file_path.as_deref(), Some(target.to_str().unwrap()));

        std::fs::write(dir.join("existing.mp4"), b"other").unwrap();
        assert!(engine.rename(&dl.id, "existing").is_err());
        assert!(target.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn add_download_uniquifies_existing_filename() {
        let dir = std::env::temp_dir().join(format!(
            "fdmx-unique-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let existing = dir.join("video.mp4");
        std::fs::write(&existing, b"old").unwrap();

        let db = Arc::new(Db::open_in_memory().unwrap());
        let engine = Engine::new(
            db,
            EngineConfig {
                version: "test".into(),
                exe_dir: None,
            },
        )
        .unwrap();
        let dl = engine
            .add_download(AddDownloadRequest {
                url: "https://example.com/video.mp4".into(),
                filename: Some("video.mp4".into()),
                directory: Some(dir.display().to_string()),
                start_now: Some(false),
                ..Default::default()
            })
            .unwrap();

        assert_eq!(dl.filename, "video (1).mp4");
        assert_eq!(
            dl.file_path.as_deref(),
            Some(dir.join("video (1).mp4").to_str().unwrap())
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn weak_browser_filename_uses_probe_filename() {
        assert_eq!(
            resolve_http_filename(
                "Attachment.bin",
                Some("invoice.pdf"),
                Some("application/octet-stream"),
                None,
                "browser",
                Some("Gmail"),
            ),
            "invoice.pdf"
        );
    }

    #[test]
    fn weak_browser_filename_uses_mime_extension() {
        assert_eq!(
            resolve_http_filename(
                "download",
                None,
                Some("application/pdf"),
                None,
                "browser",
                Some("Gmail attachment"),
            ),
            "Gmail attachment.pdf"
        );
        assert_eq!(
            resolve_http_filename(
                "file.bin",
                None,
                Some("application/zip"),
                None,
                "browser",
                None,
            ),
            "file.zip"
        );
    }

    #[test]
    fn intentional_filename_is_preserved() {
        assert_eq!(
            resolve_http_filename(
                "My report.pdf",
                Some("server-name.pdf"),
                Some("application/pdf"),
                None,
                "user",
                None,
            ),
            "My report.pdf"
        );
    }

    #[test]
    fn unique_weak_filename_is_corrected() {
        assert_eq!(
            resolve_http_filename(
                "Attachment (1).bin",
                Some("photo.jpg"),
                Some("image/jpeg"),
                None,
                "browser",
                None,
            ),
            "photo.jpg"
        );
    }

    #[test]
    fn domain_like_browser_filename_is_not_an_extension() {
        assert_eq!(
            resolve_http_filename(
                "www.google.com",
                None,
                Some("application/vnd.android.package-archive"),
                None,
                "browser",
                Some("Google Play Games"),
            ),
            "Google Play Games.apk"
        );
        assert_eq!(
            resolve_http_filename(
                "www.google.com",
                Some("installer.exe"),
                Some("application/octet-stream"),
                None,
                "browser",
                None,
            ),
            "installer.exe"
        );
        assert_eq!(
            resolve_http_filename(
                "game.com",
                None,
                Some("application/octet-stream"),
                Some("exe"),
                "browser",
                None,
            ),
            "game.exe"
        );
    }

    async fn respond_once(status: &str, headers: &[(&str, &str)], body: &[u8]) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let mut head = format!("HTTP/1.1 {status}\r\n");
        for (name, value) in headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str(&format!(
            "content-length: {}\r\nconnection: close\r\n\r\n",
            body.len()
        ));
        let mut response = head.into_bytes();
        response.extend_from_slice(body);
        tokio::spawn(async move {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let mut buf = Vec::new();
            let mut chunk = [0u8; 1024];
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = match socket.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                buf.extend_from_slice(&chunk[..n]);
            }
            let _ = socket.write_all(&response).await;
            let _ = socket.shutdown().await;
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn browser_verification_uses_content_disposition_and_magic() {
        let base = respond_once(
            "200 OK",
            &[
                ("content-type", "application/octet-stream"),
                (
                    "content-disposition",
                    "attachment; filename=\"GooglePlayGames.exe\"",
                ),
            ],
            b"MZpayload",
        )
        .await;
        let engine = Engine::new(
            Arc::new(Db::open_in_memory().unwrap()),
            EngineConfig {
                version: "test".into(),
                exe_dir: None,
            },
        )
        .unwrap();
        let verified = engine
            .verify_browser_download(&AddDownloadRequest {
                url: format!("{base}/download?id=secret"),
                filename: Some("www.google.com".into()),
                filename_source: Some("browser".into()),
                verify: true,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(verified.filename, "GooglePlayGames.exe");
        assert_eq!(verified.total_bytes, 9);
        assert!(verified.mime_type.is_some());
    }

    #[tokio::test]
    async fn browser_verification_rejects_html_login_page() {
        let base = respond_once(
            "200 OK",
            &[("content-type", "text/html; charset=utf-8")],
            b"<!doctype html><html><body>Sign in</body></html>",
        )
        .await;
        let engine = Engine::new(
            Arc::new(Db::open_in_memory().unwrap()),
            EngineConfig {
                version: "test".into(),
                exe_dir: None,
            },
        )
        .unwrap();
        let error = engine
            .verify_browser_download(&AddDownloadRequest {
                url: format!("{base}/download"),
                filename: Some("www.google.com".into()),
                filename_source: Some("browser".into()),
                verify: true,
                ..Default::default()
            })
            .await
            .unwrap_err();
        assert!(error.to_string().contains("HTML"));
    }

    #[test]
    fn content_disposition_beats_browser_filename_but_not_user_name() {
        assert_eq!(
            resolve_http_filename(
                "setup.exe",
                Some("GooglePlayGames.exe"),
                Some("application/octet-stream"),
                None,
                "browser",
                None,
            ),
            "GooglePlayGames.exe"
        );
        assert_eq!(
            resolve_http_filename(
                "My Setup.exe",
                Some("GooglePlayGames.exe"),
                Some("application/octet-stream"),
                None,
                "user",
                None,
            ),
            "My Setup.exe"
        );
    }

    #[test]
    fn content_disposition_supports_extended_filename_encoding() {
        let disposition = util::parse_content_disposition(
            "attachment; filename=\"fallback.exe\"; filename*=UTF-8''Install%20Google%20Play%20Games.exe",
        );
        assert_eq!(
            resolve_http_filename_with_final_url(
                "download.exe",
                disposition.as_deref(),
                Some("application/x-msdownload"),
                None,
                "browser",
                Some("Google Play Games"),
                Some("https://example.com/download?id=secret"),
            ),
            "Install Google Play Games.exe"
        );
    }

    #[test]
    fn generic_url_placeholders_are_replaced_by_better_sources() {
        assert_eq!(
            resolve_http_filename_with_final_url(
                "download.exe",
                None,
                Some("application/x-msdownload"),
                None,
                "browser",
                Some("Google Play Games"),
                Some("https://example.com/download?id=secret"),
            ),
            "Google Play Games.exe"
        );
        assert_eq!(
            resolve_http_filename_with_final_url(
                "setup.exe",
                None,
                Some("application/x-msdownload"),
                None,
                "browser",
                Some("Google Play Games"),
                Some("https://cdn.example.com/files/Setup.exe"),
            ),
            "Google Play Games.exe"
        );
        assert_eq!(
            resolve_http_filename_with_final_url(
                "ChromeSuggested.exe",
                None,
                Some("application/x-msdownload"),
                None,
                "browser",
                Some("Google Play Games"),
                Some("https://cdn.example.com/files/Other.exe"),
            ),
            "ChromeSuggested.exe"
        );
        assert_eq!(
            resolve_http_filename_with_final_url(
                "videoplayback.bin",
                None,
                Some("video/mp4"),
                None,
                "url",
                Some("Funny Cat Video"),
                Some("https://rr1.googlevideo.com/videoplayback?id=secret"),
            ),
            "Funny Cat Video.mp4"
        );
    }

    #[test]
    fn redirected_url_path_beats_title_when_browser_name_is_generic() {
        assert_eq!(
            resolve_http_filename_with_final_url(
                "download.exe",
                None,
                Some("application/x-msdownload"),
                None,
                "browser",
                Some("Google Play Games"),
                Some("https://cdn.example.com/files/Install-GooglePlayGames.exe?token=secret"),
            ),
            "Install-GooglePlayGames.exe"
        );
    }

    async fn spawn_mock_download_server(
        redirect: bool,
        disposition: Option<&'static str>,
    ) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        const BODY: &[u8] = b"MZpayload";
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let disposition = disposition.map(str::to_string);
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let disposition = disposition.clone();
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut chunk = [0u8; 4096];
                    while !buf.windows(4).any(|window| window == b"\r\n\r\n") {
                        let n = match socket.read(&mut chunk).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => n,
                        };
                        buf.extend_from_slice(&chunk[..n]);
                        if buf.len() > 65536 {
                            break;
                        }
                    }
                    let request = String::from_utf8_lossy(&buf);
                    let mut first = request.lines().next().unwrap_or("").split_whitespace();
                    let method = first.next().unwrap_or("");
                    let target = first.next().unwrap_or("");
                    let path = target.split('?').next().unwrap_or("");
                    let response = if redirect && path != "/files/Install-GooglePlayGames.exe" {
                        b"HTTP/1.1 302 Found\r\nlocation: /files/Install-GooglePlayGames.exe?token=secret\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".to_vec()
                    } else {
                        let mut head = format!(
                            "HTTP/1.1 200 OK\r\ncontent-type: application/x-msdownload\r\ncontent-length: {}\r\nconnection: close\r\n",
                            BODY.len()
                        );
                        if let Some(disposition) = &disposition {
                            head.push_str(&format!("content-disposition: {disposition}\r\n"));
                        }
                        head.push_str("\r\n");
                        let mut out = head.into_bytes();
                        if method != "HEAD" {
                            out.extend_from_slice(BODY);
                        }
                        out
                    };
                    let _ = socket.write_all(&response).await;
                    let _ = socket.shutdown().await;
                });
            }
        });
        format!("http://{addr}")
    }

    fn test_download_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "fdmx-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    async fn wait_for_download(engine: &Arc<Engine>, id: &str) -> Download {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let current = engine.db.get_download(id).unwrap().unwrap();
            if matches!(
                current.status,
                DownloadStatus::Completed | DownloadStatus::Failed | DownloadStatus::Cancelled
            ) {
                return current;
            }
            assert!(
                Instant::now() < deadline,
                "download did not finish: status={:?} error={:?}",
                current.status,
                current.error
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn run_mock_download(engine: &Arc<Engine>, req: AddDownloadRequest) -> Download {
        let dl = engine.add_download(req).unwrap();
        start_task(engine, dl.clone());
        wait_for_download(engine, &dl.id).await
    }

    #[tokio::test]
    async fn download_uses_get_content_disposition_from_actual_response() {
        let base = spawn_mock_download_server(
            false,
            Some("attachment; filename*=UTF-8''Install-GooglePlayGames.exe"),
        )
        .await;
        let dir = test_download_dir("get-disposition");
        let db = Arc::new(Db::open_in_memory().unwrap());
        let engine = Engine::new(
            db.clone(),
            EngineConfig {
                version: "test".into(),
                exe_dir: None,
            },
        )
        .unwrap();
        let dl = run_mock_download(
            &engine,
            AddDownloadRequest {
                url: format!("{base}/download?id=secret"),
                filename: Some("download.exe".into()),
                filename_source: Some("browser".into()),
                title: Some("Google Play Games".into()),
                directory: Some(dir.display().to_string()),
                kind: Some("http".into()),
                ..Default::default()
            },
        )
        .await;
        assert_eq!(
            dl.status,
            DownloadStatus::Completed,
            "error: {:?}",
            dl.error
        );
        assert_eq!(dl.filename, "Install-GooglePlayGames.exe");
        let expected = dir.join("Install-GooglePlayGames.exe");
        assert_eq!(dl.file_path.as_deref(), Some(expected.to_str().unwrap()));
        assert_eq!(std::fs::read(&expected).unwrap(), b"MZpayload");
        let stored = db.get_download(&dl.id).unwrap().unwrap();
        assert_eq!(stored.filename, dl.filename);
        assert_eq!(stored.file_path, dl.file_path);
        std::fs::remove_dir_all(dir).ok();
    }

    #[tokio::test]
    async fn download_uses_redirected_url_filename_when_no_disposition_exists() {
        let base = spawn_mock_download_server(true, None).await;
        let dir = test_download_dir("redirect-url");
        let db = Arc::new(Db::open_in_memory().unwrap());
        let engine = Engine::new(
            db.clone(),
            EngineConfig {
                version: "test".into(),
                exe_dir: None,
            },
        )
        .unwrap();
        let dl = run_mock_download(
            &engine,
            AddDownloadRequest {
                url: format!("{base}/download?id=secret"),
                filename: Some("download.exe".into()),
                filename_source: Some("browser".into()),
                title: Some("Google Play Games".into()),
                directory: Some(dir.display().to_string()),
                kind: Some("http".into()),
                ..Default::default()
            },
        )
        .await;
        assert_eq!(
            dl.status,
            DownloadStatus::Completed,
            "error: {:?}",
            dl.error
        );
        assert_eq!(dl.filename, "Install-GooglePlayGames.exe");
        let expected = dir.join("Install-GooglePlayGames.exe");
        assert_eq!(dl.file_path.as_deref(), Some(expected.to_str().unwrap()));
        assert!(expected.exists());
        let stored = db.get_download(&dl.id).unwrap().unwrap();
        assert_eq!(stored.filename, dl.filename);
        assert_eq!(stored.file_path, dl.file_path);
        std::fs::remove_dir_all(dir).ok();
    }

    #[tokio::test]
    async fn download_duplicate_keeps_full_name_and_appends_next_number() {
        let base = spawn_mock_download_server(
            false,
            Some("attachment; filename=\"Install-GooglePlayGames.exe\""),
        )
        .await;
        let dir = test_download_dir("duplicate-name");
        std::fs::write(dir.join("Install-GooglePlayGames.exe"), b"old").unwrap();
        std::fs::write(dir.join("Install-GooglePlayGames (1).exe"), b"older").unwrap();
        let db = Arc::new(Db::open_in_memory().unwrap());
        let engine = Engine::new(
            db.clone(),
            EngineConfig {
                version: "test".into(),
                exe_dir: None,
            },
        )
        .unwrap();
        let dl = run_mock_download(
            &engine,
            AddDownloadRequest {
                url: format!("{base}/download?id=secret"),
                filename: Some("download.exe".into()),
                filename_source: Some("browser".into()),
                title: Some("Google Play Games".into()),
                directory: Some(dir.display().to_string()),
                kind: Some("http".into()),
                ..Default::default()
            },
        )
        .await;
        assert_eq!(
            dl.status,
            DownloadStatus::Completed,
            "error: {:?}",
            dl.error
        );
        assert_eq!(dl.filename, "Install-GooglePlayGames (2).exe");
        let expected = dir.join("Install-GooglePlayGames (2).exe");
        assert_eq!(dl.file_path.as_deref(), Some(expected.to_str().unwrap()));
        assert_eq!(std::fs::read(&expected).unwrap(), b"MZpayload");
        assert_eq!(
            std::fs::read(dir.join("Install-GooglePlayGames.exe")).unwrap(),
            b"old"
        );
        assert_eq!(
            std::fs::read(dir.join("Install-GooglePlayGames (1).exe")).unwrap(),
            b"older"
        );
        let stored = db.get_download(&dl.id).unwrap().unwrap();
        assert_eq!(stored.filename, dl.filename);
        assert_eq!(stored.file_path, dl.file_path);
        std::fs::remove_dir_all(dir).ok();
    }
}
