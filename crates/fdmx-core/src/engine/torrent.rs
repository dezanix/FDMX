use crate::error::{Error, Result};
use crate::models::{ActiveProgress, Download, Settings, TorrentFileEntry};
use crate::util;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use librqbit::limits::LimitsConfig;
use librqbit::{AddTorrent, AddTorrentOptions, ListenerOptions, SessionOptions, TorrentStats};
use std::net::SocketAddr;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const MAX_TORRENT_FILE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_TORRENT_BASE64_LEN: usize = MAX_TORRENT_FILE_BYTES.div_ceil(3) * 4 + 4;

const META_TORRENT: &str = "torrent";

fn torrent_meta(dl: &Download) -> Option<&serde_json::Value> {
    dl.meta.as_ref()?.get(META_TORRENT)
}

pub fn is_torrent(dl: &Download) -> bool {
    dl.kind == crate::models::DownloadKind::Torrent
}

pub fn magnet_name(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    parsed
        .query_pairs()
        .find(|(key, _)| key == "dn")
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub fn validate_torrent_base64(data: &str) -> Result<()> {
    if data.trim().is_empty() {
        return Err(Error::Message("the torrent file is empty".into()));
    }
    if data.len() > MAX_TORRENT_BASE64_LEN {
        return Err(Error::Message(
            "the torrent file is too large (maximum 16 MB)".into(),
        ));
    }
    let bytes = STANDARD
        .decode(data)
        .map_err(|_| Error::Message("the torrent file is not valid base64".into()))?;
    if bytes.is_empty() {
        return Err(Error::Message("the torrent file is empty".into()));
    }
    if bytes.len() > MAX_TORRENT_FILE_BYTES {
        return Err(Error::Message(
            "the torrent file is too large (maximum 16 MB)".into(),
        ));
    }
    Ok(())
}

pub fn build_source_meta(source_kind: &str, source: &str, name: Option<&str>) -> serde_json::Value {
    serde_json::json!({
        "sourceKind": source_kind,
        "source": source,
        "name": name,
    })
}

pub fn set_source_meta(dl: &mut Download, value: serde_json::Value) {
    let mut meta = dl.meta.take().unwrap_or_else(|| serde_json::json!({}));
    if !meta.is_object() {
        meta = serde_json::json!({});
    }
    if let Some(object) = meta.as_object_mut() {
        object.insert(META_TORRENT.into(), value);
    }
    dl.meta = Some(meta);
}

pub fn source_label(dl: &Download) -> Option<String> {
    torrent_meta(dl)?
        .get("name")
        .and_then(|value| value.as_str())
        .map(|value| value.to_string())
        .filter(|value| !value.is_empty())
}

pub fn source(dl: &Download) -> Result<AddTorrent<'static>> {
    let meta =
        torrent_meta(dl).ok_or_else(|| Error::Message("torrent source is missing".into()))?;
    let kind = meta
        .get("sourceKind")
        .and_then(|value| value.as_str())
        .unwrap_or("magnet");
    let value = meta
        .get("source")
        .and_then(|value| value.as_str())
        .ok_or_else(|| Error::Message("torrent source is missing".into()))?;
    match kind {
        "magnet" | "url" => Ok(AddTorrent::from_url(value.to_string())),
        "file" => {
            validate_torrent_base64(value)?;
            let bytes = STANDARD
                .decode(value)
                .map_err(|_| Error::Message("the torrent file is not valid base64".into()))?;
            Ok(AddTorrent::from_bytes(bytes))
        }
        other => Err(Error::Message(format!("unknown torrent source '{other}'"))),
    }
}

pub fn only_files(dl: &Download) -> Option<Vec<usize>> {
    let files = files_from_meta(dl);
    if files.is_empty() {
        return None;
    }
    let selected: Vec<usize> = files
        .iter()
        .filter(|file| file.selected)
        .map(|file| file.index)
        .collect();
    if selected.len() == files.len() {
        None
    } else {
        Some(selected)
    }
}

pub fn session_options(settings: &Settings) -> SessionOptions {
    let mut listen = ListenerOptions {
        enable_upnp_port_forwarding: settings.torrent_upnp,
        ..Default::default()
    };
    if settings.torrent_port > 0 {
        listen.listen_addr = SocketAddr::from(([0, 0, 0, 0], settings.torrent_port));
        listen.announce_port = Some(settings.torrent_port);
    }
    SessionOptions {
        listen: Some(listen),
        peer_limit: Some(settings.torrent_peer_limit as usize),
        ratelimits: limits(settings.global_speed_limit),
        client_name_and_version: Some("FDMX/1.1.1".into()),
        ..Default::default()
    }
}

pub fn add_options(dl: &Download, settings: &Settings) -> AddTorrentOptions {
    AddTorrentOptions {
        paused: false,
        overwrite: true,
        output_folder: Some(dl.directory.clone()),
        peer_limit: Some(settings.torrent_peer_limit as usize),
        ratelimits: limits(dl.speed_limit.unwrap_or(settings.per_download_limit)),
        ..Default::default()
    }
}

pub fn limits(bps: u64) -> LimitsConfig {
    LimitsConfig {
        upload_bps: None,
        download_bps: NonZeroU32::new(bps.min(u32::MAX as u64) as u32),
    }
}

pub fn update_session_limits(session: &Arc<librqbit::Session>, settings: &Settings) {
    session.ratelimits.set_download_bps(NonZeroU32::new(
        settings.global_speed_limit.min(u32::MAX as u64) as u32,
    ));
}

pub fn info_hash(handle: &librqbit::ManagedTorrent) -> String {
    handle
        .info_hash()
        .0
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn files(handle: &librqbit::ManagedTorrent) -> Result<Vec<TorrentFileEntry>> {
    let stats = handle.stats();
    let only = handle.only_files();
    handle
        .with_metadata(|metadata| {
            metadata
                .file_infos
                .iter()
                .enumerate()
                .map(|(index, file)| TorrentFileEntry {
                    index,
                    name: file.relative_filename.to_string_lossy().replace('\\', "/"),
                    length: file.len,
                    downloaded: stats.file_progress.get(index).copied().unwrap_or(0),
                    selected: only
                        .as_ref()
                        .map(|selected| selected.contains(&index))
                        .unwrap_or(true),
                })
                .collect()
        })
        .map_err(|error| Error::Message(error.to_string()))
}

pub struct Snapshot {
    pub downloaded: u64,
    pub total: u64,
    pub uploaded: u64,
    pub download_speed: f64,
    pub upload_speed: f64,
    pub peers: u16,
    pub seeders: u16,
    pub ratio: f64,
    pub eta: Option<u64>,
    pub finished: bool,
    pub error: Option<String>,
}

pub fn snapshot(handle: &librqbit::ManagedTorrent) -> Snapshot {
    let stats: TorrentStats = handle.stats();
    let download_speed = stats
        .live
        .as_ref()
        .map(|live| live.download_speed.as_bytes() as f64)
        .unwrap_or(0.0);
    let upload_speed = stats
        .live
        .as_ref()
        .map(|live| live.upload_speed.as_bytes() as f64)
        .unwrap_or(0.0);
    let (peers, seeders) = stats
        .live
        .as_ref()
        .map(|live| {
            (
                live.snapshot.peer_stats.live.min(u16::MAX as u32) as u16,
                live.snapshot.peer_stats.live_seeders.min(u16::MAX as u32) as u16,
            )
        })
        .unwrap_or((0, 0));
    let total = stats.total_bytes.max(stats.progress_bytes);
    let eta = if download_speed > 1024.0 && total > stats.progress_bytes {
        Some(((total - stats.progress_bytes) as f64 / download_speed) as u64)
    } else {
        None
    };
    Snapshot {
        downloaded: stats.progress_bytes,
        total,
        uploaded: stats.uploaded_bytes,
        download_speed,
        upload_speed,
        peers,
        seeders,
        ratio: if stats.progress_bytes > 0 {
            stats.uploaded_bytes as f64 / stats.progress_bytes as f64
        } else {
            0.0
        },
        eta,
        finished: stats.finished || (total > 0 && stats.progress_bytes >= total),
        error: stats.error,
    }
}

pub fn progress(id: &str, snapshot: &Snapshot, seeding: bool, peak: f64) -> ActiveProgress {
    ActiveProgress {
        id: id.to_string(),
        downloaded: snapshot.downloaded,
        total: snapshot.total,
        speed: snapshot.download_speed,
        average: snapshot.download_speed,
        peak,
        connections: snapshot.peers,
        eta: snapshot.eta,
        segments_done: 0,
        segments_total: 0,
        uploaded: snapshot.uploaded,
        upload_speed: snapshot.upload_speed,
        peers: snapshot.peers,
        seeders: snapshot.seeders,
        ratio: snapshot.ratio,
        torrent: true,
        seeding,
    }
}

pub struct Destination {
    pub name: String,
    pub path: PathBuf,
    pub files: Vec<TorrentFileEntry>,
    pub total: u64,
}

pub fn destination(dl: &Download, handle: &librqbit::ManagedTorrent) -> Result<Destination> {
    let files = files(handle)?;
    let folder = handle.output_folder().to_path_buf();
    let single = files.len() == 1 && !files[0].name.contains('/') && !files[0].name.contains('\\');
    let name = if single {
        Path::new(&files[0].name)
            .file_name()
            .and_then(|name| name.to_str())
            .map(|name| name.to_string())
            .unwrap_or_else(|| dl.filename.clone())
    } else {
        handle
            .name()
            .map(|name| util::sanitize_filename(&name))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| dl.filename.clone())
    };
    let path = if single { folder.join(&name) } else { folder };
    let total = files.iter().map(|file| file.length).sum();
    Ok(Destination {
        name,
        path,
        files,
        total,
    })
}

pub fn update_meta_files(dl: &mut Download, destination: &Destination, info_hash: &str) {
    let mut meta = dl.meta.take().unwrap_or_else(|| serde_json::json!({}));
    if !meta.is_object() {
        meta = serde_json::json!({});
    }
    if let Some(torrent) = meta
        .as_object_mut()
        .and_then(|object| object.get_mut(META_TORRENT))
        .and_then(|torrent| torrent.as_object_mut())
    {
        torrent.insert(
            "files".into(),
            serde_json::to_value(&destination.files).unwrap_or(serde_json::Value::Null),
        );
        torrent.insert(
            "infoHash".into(),
            serde_json::Value::String(info_hash.to_string()),
        );
    }
    dl.meta = Some(meta);
}

pub fn files_from_meta(dl: &Download) -> Vec<TorrentFileEntry> {
    torrent_meta(dl)
        .and_then(|meta| meta.get("files"))
        .and_then(|files| serde_json::from_value(files.clone()).ok())
        .unwrap_or_default()
}

pub fn torrent_files_directory(dl: &Download) -> PathBuf {
    dl.file_path
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(&dl.directory))
}

pub fn seed_ratio(settings: &Settings) -> f64 {
    if settings.torrent_seed_after_complete {
        settings.torrent_seed_ratio.max(0.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::DownloadKind;

    fn download(url: &str) -> Download {
        Download {
            id: "x".into(),
            url: url.into(),
            final_url: None,
            filename: "x".into(),
            directory: "C:\\Downloads".into(),
            file_path: None,
            temp_path: None,
            category: "Other".into(),
            kind: DownloadKind::Torrent,
            status: crate::models::DownloadStatus::Queued,
            total_bytes: 0,
            downloaded_bytes: 0,
            resumable: true,
            connections: 1,
            active_connections: 0,
            priority: 0,
            speed_limit: None,
            max_connections: None,
            mime_type: None,
            etag: None,
            last_modified: None,
            checksum_algorithm: None,
            checksum_expected: None,
            checksum_actual: None,
            error: None,
            retry_count: 0,
            created_at: String::new(),
            started_at: None,
            completed_at: None,
            updated_at: String::new(),
            peak_speed: 0,
            meta: None,
        }
    }

    #[test]
    fn extracts_magnet_display_name() {
        let url = "magnet:?xt=urn:btih:abc&dn=My%20Download&tr=udp%3A%2F%2Ftracker";
        assert_eq!(magnet_name(url).as_deref(), Some("My Download"));
    }

    #[test]
    fn rejects_oversized_torrent_payloads() {
        let payload = "A".repeat(MAX_TORRENT_BASE64_LEN + 1);
        assert!(validate_torrent_base64(&payload).is_err());
    }

    #[test]
    fn reads_magnet_source_from_meta() {
        let mut dl = download("magnet:?xt=urn:btih:abc");
        set_source_meta(
            &mut dl,
            build_source_meta("magnet", "magnet:?xt=urn:btih:abc", Some("movie")),
        );
        assert!(source(&dl).is_ok());
        assert_eq!(source_label(&dl).as_deref(), Some("movie"));
    }
}
