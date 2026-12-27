use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Seeding,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

impl DownloadStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            DownloadStatus::Queued => "queued",
            DownloadStatus::Downloading => "downloading",
            DownloadStatus::Seeding => "seeding",
            DownloadStatus::Paused => "paused",
            DownloadStatus::Completed => "completed",
            DownloadStatus::Failed => "failed",
            DownloadStatus::Cancelled => "cancelled",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "downloading" => DownloadStatus::Downloading,
            "seeding" => DownloadStatus::Seeding,
            "paused" => DownloadStatus::Paused,
            "completed" => DownloadStatus::Completed,
            "failed" => DownloadStatus::Failed,
            "cancelled" => DownloadStatus::Cancelled,
            _ => DownloadStatus::Queued,
        }
    }
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            DownloadStatus::Queued
                | DownloadStatus::Downloading
                | DownloadStatus::Seeding
                | DownloadStatus::Paused
        )
    }
    pub fn is_running(&self) -> bool {
        matches!(self, DownloadStatus::Downloading | DownloadStatus::Seeding)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadKind {
    Http,
    Hls,
    Dash,
    Site,
    Torrent,
}

impl DownloadKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            DownloadKind::Http => "http",
            DownloadKind::Hls => "hls",
            DownloadKind::Dash => "dash",
            DownloadKind::Site => "site",
            DownloadKind::Torrent => "torrent",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "hls" => DownloadKind::Hls,
            "dash" => DownloadKind::Dash,
            "site" | "ytdlp" | "youtube" => DownloadKind::Site,
            "torrent" | "magnet" => DownloadKind::Torrent,
            _ => DownloadKind::Http,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: String,
    pub url: String,
    pub final_url: Option<String>,
    pub filename: String,
    pub directory: String,
    pub file_path: Option<String>,
    pub temp_path: Option<String>,
    pub category: String,
    pub kind: DownloadKind,
    pub status: DownloadStatus,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub downloaded_bytes: u64,
    #[serde(default)]
    pub resumable: bool,
    #[serde(default = "one_u16")]
    pub connections: u16,
    #[serde(default)]
    pub active_connections: u16,
    #[serde(default)]
    pub priority: i32,
    pub speed_limit: Option<u64>,
    pub max_connections: Option<u16>,
    pub mime_type: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub checksum_algorithm: Option<String>,
    pub checksum_expected: Option<String>,
    pub checksum_actual: Option<String>,
    pub error: Option<String>,
    #[serde(default)]
    pub retry_count: u32,
    pub created_at: String,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub updated_at: String,
    #[serde(default)]
    pub peak_speed: u64,
    pub meta: Option<serde_json::Value>,
}

fn one_u16() -> u16 {
    1
}

impl Download {
    pub fn total_size_known(&self) -> bool {
        self.total_bytes > 0 && matches!(self.kind, DownloadKind::Http | DownloadKind::Torrent)
    }

    pub fn progress(&self) -> f64 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.downloaded_bytes as f64 / self.total_bytes as f64).clamp(0.0, 1.0)
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecksumSpec {
    pub algorithm: String,
    pub expected: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddDownloadRequest {
    pub url: String,
    pub filename: Option<String>,
    pub directory: Option<String>,
    pub category: Option<String>,
    pub priority: Option<i32>,
    pub connections: Option<u16>,
    pub speed_limit: Option<u64>,
    pub headers: Option<HashMap<String, String>>,
    pub cookies: Option<String>,
    pub user_agent: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub checksum: Option<ChecksumSpec>,
    pub kind: Option<String>,
    pub title: Option<String>,
    pub start_now: Option<bool>,
    pub allow_duplicate: Option<bool>,
    pub referer: Option<String>,
    pub variant_id: Option<String>,
    pub source_page: Option<String>,
    pub format: Option<String>,
    pub audio_only: Option<bool>,
    #[serde(default)]
    pub torrent_data: Option<String>,
    #[serde(default)]
    pub torrent_name: Option<String>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub content_type: Option<String>,
    #[serde(default)]
    pub filename_source: Option<String>,
    #[serde(default)]
    pub verify: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadRequest {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub mime: Option<String>,
    #[serde(default)]
    pub referer: Option<String>,
    #[serde(default)]
    pub source_page: Option<String>,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub cookies: Option<String>,
    #[serde(default)]
    pub headers: Option<HashMap<String, String>>,
    #[serde(default)]
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub id: i64,
    pub download_id: String,
    pub idx: u32,
    pub start: u64,
    pub end: u64,
    pub downloaded: u64,
    pub status: String,
}

impl Segment {
    pub fn len(&self) -> u64 {
        self.end.saturating_sub(self.start) + 1
    }
    pub fn is_complete(&self) -> bool {
        self.downloaded >= self.len()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaVariant {
    pub id: String,
    pub label: String,
    pub url: String,
    pub height: Option<u32>,
    pub width: Option<u32>,
    pub bandwidth: Option<u64>,
    pub codecs: Option<String>,
    pub audio_only: bool,
    pub container: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaProbe {
    pub title: Option<String>,
    pub kind: String,
    pub url: String,
    pub variants: Vec<MediaVariant>,
    pub drm: bool,
    pub note: Option<String>,
    pub duration_secs: Option<f64>,
    pub source_page: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedMedia {
    pub id: String,
    pub url: String,
    pub page_url: Option<String>,
    pub title: Option<String>,
    pub thumbnail: Option<String>,
    pub mime: Option<String>,
    pub kind: String,
    pub size: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration: Option<f64>,
    pub has_audio: Option<bool>,
    pub browser: Option<String>,
    pub detected_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: String,
    pub name: String,
    pub extensions: Vec<String>,
    pub directory: Option<String>,
    pub builtin: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SchedulerKind {
    StartAt,
    PauseAt,
    DailyWindow,
    SpeedWindow,
}

impl SchedulerKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            SchedulerKind::StartAt => "start_at",
            SchedulerKind::PauseAt => "pause_at",
            SchedulerKind::DailyWindow => "daily_window",
            SchedulerKind::SpeedWindow => "speed_window",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "pause_at" => SchedulerKind::PauseAt,
            "daily_window" => SchedulerKind::DailyWindow,
            "speed_window" => SchedulerKind::SpeedWindow,
            _ => SchedulerKind::StartAt,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchedulerTask {
    pub id: String,
    pub name: String,
    pub kind: SchedulerKind,
    pub enabled: bool,
    pub at: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub speed_limit: Option<u64>,
    pub next_run: Option<String>,
    pub last_run: Option<String>,
    pub payload: HashMap<String, String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEvent {
    pub id: i64,
    pub download_id: Option<String>,
    pub event: String,
    pub detail: Option<String>,
    pub at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveProgress {
    pub id: String,
    pub downloaded: u64,
    pub total: u64,
    pub speed: f64,
    pub average: f64,
    pub peak: f64,
    pub connections: u16,
    pub eta: Option<u64>,
    pub segments_done: u32,
    pub segments_total: u32,
    #[serde(default)]
    pub uploaded: u64,
    #[serde(default)]
    pub upload_speed: f64,
    #[serde(default)]
    pub peers: u16,
    #[serde(default)]
    pub seeders: u16,
    #[serde(default)]
    pub ratio: f64,
    #[serde(default)]
    pub torrent: bool,
    #[serde(default)]
    pub seeding: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentFileEntry {
    pub index: usize,
    pub name: String,
    pub length: u64,
    pub downloaded: u64,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressBatch {
    pub active: Vec<ActiveProgress>,
    pub total_speed: f64,
    pub total_downloaded: u64,
    pub timestamp: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfo {
    pub version: String,
    pub download_dir: String,
    pub free_space: u64,
    pub total_downloaded: u64,
    pub completed_count: u64,
    pub active_count: u64,
    pub failed_count: u64,
    pub total_files: u64,
    pub ffmpeg_available: bool,
    pub ffmpeg_path: Option<String>,
    #[serde(default)]
    pub ytdlp_available: bool,
    #[serde(default)]
    pub ytdlp_path: Option<String>,
    pub platform: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationSettings {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub on_started: bool,
    #[serde(default = "default_true")]
    pub on_completed: bool,
    #[serde(default = "default_true")]
    pub on_failed: bool,
    #[serde(default = "default_true")]
    pub on_scheduled: bool,
    #[serde(default = "default_true")]
    pub sound: bool,
}

fn default_true() -> bool {
    true
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            on_started: true,
            on_completed: true,
            on_failed: true,
            on_scheduled: true,
            sound: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_accent")]
    pub accent: String,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "crate::util::default_download_dir_string")]
    pub download_dir: String,
    #[serde(default = "default_true")]
    pub ask_video_quality: bool,
    #[serde(default)]
    pub clipboard_monitor: bool,
    #[serde(default = "default_true")]
    pub auto_update_check: bool,
    #[serde(default = "default_simultaneous")]
    pub simultaneous_downloads: u8,
    #[serde(default = "default_connections")]
    pub max_connections: u16,
    #[serde(default)]
    pub default_priority: i32,
    #[serde(default = "default_retry")]
    pub max_retries: u32,
    #[serde(default = "default_true")]
    pub auto_categorize: bool,
    #[serde(default = "default_true")]
    pub resume_on_start: bool,
    #[serde(default = "default_timeout")]
    pub connection_timeout_secs: u64,
    #[serde(default)]
    pub global_speed_limit: u64,
    #[serde(default)]
    pub per_download_limit: u64,
    #[serde(default)]
    pub proxy: String,
    #[serde(default = "default_user_agent")]
    pub user_agent: String,
    #[serde(default)]
    pub launch_on_startup: bool,
    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,
    #[serde(default = "default_startup_behavior")]
    pub startup_behavior: String,
    #[serde(default = "default_true")]
    pub floating_button: bool,
    #[serde(default = "default_true")]
    pub media_detection: bool,
    #[serde(default = "default_true")]
    pub context_menu: bool,
    #[serde(default)]
    pub notifications: NotificationSettings,
    #[serde(default = "default_true")]
    pub tray_speed: bool,
    #[serde(default)]
    pub auto_remux: bool,
    #[serde(default)]
    pub torrent_seed_after_complete: bool,
    #[serde(default = "default_torrent_seed_ratio")]
    pub torrent_seed_ratio: f64,
    #[serde(default)]
    pub torrent_port: u16,
    #[serde(default = "default_true")]
    pub torrent_upnp: bool,
    #[serde(default = "default_torrent_peer_limit")]
    pub torrent_peer_limit: u16,
    #[serde(default)]
    pub extension_ids: Vec<String>,
    #[serde(default = "default_true")]
    pub confirm_on_exit: bool,
    #[serde(default)]
    pub diagnostics: bool,
}

fn default_theme() -> String {
    "system".into()
}
fn default_accent() -> String {
    "#9becce".into()
}
fn default_language() -> String {
    "en".into()
}
fn default_simultaneous() -> u8 {
    4
}
fn default_connections() -> u16 {
    8
}
fn default_retry() -> u32 {
    5
}
fn default_timeout() -> u64 {
    30
}
fn default_startup_behavior() -> String {
    "dashboard".into()
}
fn default_torrent_seed_ratio() -> f64 {
    2.0
}
fn default_torrent_peer_limit() -> u16 {
    50
}
pub fn default_user_agent() -> String {
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 FDMX/1.0".into()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            accent: default_accent(),
            language: default_language(),
            download_dir: crate::util::default_download_dir_string(),
            ask_video_quality: true,
            clipboard_monitor: false,
            auto_update_check: true,
            simultaneous_downloads: default_simultaneous(),
            max_connections: default_connections(),
            default_priority: 0,
            max_retries: default_retry(),
            auto_categorize: true,
            resume_on_start: true,
            connection_timeout_secs: default_timeout(),
            global_speed_limit: 0,
            per_download_limit: 0,
            proxy: String::new(),
            user_agent: default_user_agent(),
            launch_on_startup: true,
            minimize_to_tray: true,
            startup_behavior: default_startup_behavior(),
            floating_button: true,
            media_detection: true,
            context_menu: true,
            notifications: NotificationSettings::default(),
            tray_speed: true,
            auto_remux: false,
            torrent_seed_after_complete: false,
            torrent_seed_ratio: default_torrent_seed_ratio(),
            torrent_port: 0,
            torrent_upnp: true,
            torrent_peer_limit: default_torrent_peer_limit(),
            extension_ids: Vec::new(),
            confirm_on_exit: true,
            diagnostics: false,
        }
    }
}

impl Settings {
    pub fn clamp(&mut self) {
        self.simultaneous_downloads = self.simultaneous_downloads.clamp(1, 16);
        self.max_connections = self.max_connections.clamp(1, 32);
        self.max_retries = self.max_retries.clamp(0, 20);
        self.connection_timeout_secs = self.connection_timeout_secs.clamp(5, 300);
        self.torrent_seed_ratio = self.torrent_seed_ratio.clamp(0.0, 100.0);
        self.torrent_peer_limit = self.torrent_peer_limit.clamp(1, 200);
        if !self.theme.eq_ignore_ascii_case("dark")
            && !self.theme.eq_ignore_ascii_case("light")
            && !self.theme.eq_ignore_ascii_case("system")
        {
            self.theme = "system".into();
        }
        if self.accent.eq_ignore_ascii_case("#7c5cff") || self.accent.trim().is_empty() {
            self.accent = default_accent();
        }
        if self.download_dir.trim().is_empty() {
            self.download_dir = crate::util::default_download_dir_string();
        }
    }
}
