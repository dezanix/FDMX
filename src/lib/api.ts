import { invoke } from "@tauri-apps/api/core";
import type {
  AddDownloadRequest,
  Category,
  DetectedMedia,
  Download,
  HistoryEvent,
  IntegrationStatus,
  MediaProbe,
  SchedulerTask,
  Settings,
  SystemInfo,
  ToolsStatus,
  TorrentFile,
  TorrentFileChoice,
  UpdateInfo,
} from "./types";

export const api = {
  info: () => invoke<SystemInfo>("get_system_info"),
  listDownloads: (status?: string, category?: string) =>
    invoke<Download[]>("list_downloads", { status, category }),
  getDownload: (id: string) => invoke<Download | null>("get_download", { id }),
  addDownload: (req: AddDownloadRequest) => invoke<Download>("add_download", { req }),
  addUrls: (urls: string[], directory?: string, startNow?: boolean) =>
    invoke<{ added: number; errors: string[] }>("add_download_urls", { urls, directory, startNow }),
  chooseTorrentFile: () => invoke<TorrentFileChoice | null>("choose_torrent_file"),
  torrentFiles: (id: string) => invoke<TorrentFile[]>("get_torrent_files", { id }),
  setTorrentFiles: (id: string, indices: number[]) =>
    invoke<Download>("set_torrent_files", { id, indices }),
  pause: (id: string) => invoke<void>("pause_download", { id }),
  resume: (id: string) => invoke<void>("resume_download", { id }),
  cancel: (id: string) => invoke<void>("cancel_download", { id }),
  remove: (id: string, deleteFile: boolean) =>
    invoke<void>("remove_download", { id, deleteFile }),
  rename: (id: string, name: string) =>
    invoke<Download>("rename_download", { id, name }),
  retry: (id: string) => invoke<void>("retry_download", { id }),
  pauseAll: () => invoke<void>("pause_all"),
  resumeAll: () => invoke<void>("resume_all"),
  setPriority: (id: string, priority: number) =>
    invoke<void>("set_download_priority", { id, priority }),
  setSpeedLimit: (id: string, limit: number | null) =>
    invoke<void>("set_download_speed_limit", { id, limit }),
  recheck: (id: string) => invoke<[string, boolean | null]>("recheck_integrity", { id }),
  history: (limit = 300) => invoke<HistoryEvent[]>("get_history", { limit }),
  clearHistory: () => invoke<void>("clear_history"),

  settings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  pickDirectory: () => invoke<string>("choose_directory"),

  categories: () => invoke<Category[]>("list_categories"),
  saveCategory: (category: Category) => invoke<void>("save_category", { category }),
  deleteCategory: (id: string) => invoke<void>("delete_category", { id }),

  scheduler: () => invoke<SchedulerTask[]>("list_scheduler"),
  saveScheduler: (task: SchedulerTask) => invoke<void>("save_scheduler", { task }),
  deleteScheduler: (id: string) => invoke<void>("delete_scheduler", { id }),

  detectedMedia: () => invoke<DetectedMedia[]>("list_detected_media"),
  removeDetected: (url: string) => invoke<void>("remove_detected_media", { url }),
  clearDetected: () => invoke<void>("clear_detected_media"),
  probeMedia: (url: string, title?: string, page?: string, headers?: Record<string, string>, cookies?: string, referer?: string, userAgent?: string) =>
    invoke<MediaProbe>("probe_media", { req: { url, title, page, headers, cookies, referer, userAgent } }),
  isSitePage: (url: string) => invoke<boolean>("is_site_page", { url }),
  addMediaDownload: (req: {
    url: string;
    variantId: string;
    kind: string;
    title?: string;
    pageUrl?: string;
    referer?: string;
    headers?: Record<string, string>;
    cookies?: string;
    directory?: string;
  }) => invoke<Download>("add_media_download", { req }),

  integrationStatus: () => invoke<IntegrationStatus>("integration_status"),
  registerBrowserIntegration: () => invoke<IntegrationStatus>("register_browser_integration"),
  unregisterBrowserIntegration: () => invoke<IntegrationStatus>("unregister_browser_integration"),

  ffmpegStatus: () => invoke<{ available: boolean; path?: string | null; version?: string | null }>("ffmpeg_status"),
  toolsStatus: () => invoke<ToolsStatus>("tools_status"),
  refreshTools: () => invoke<ToolsStatus>("refresh_tools"),
  mediaConvert: (req: {
    input: string;
    output: string;
    format: string;
    kind: string;
    bitrate?: number;
    quality?: number;
  }) => invoke<string>("convert_media", { req }),
  mediaMerge: (video: string, audio: string, output: string) =>
    invoke<string>("merge_media", { video, audio, output }),

  openPath: (path: string) => invoke<void>("open_path", { path }),
  revealPath: (path: string) => invoke<void>("reveal_path", { path }),
  removeFile: (path: string) => invoke<void>("delete_path", { path }),
  freeSpace: (path: string) => invoke<number>("disk_free_space", { path }),
  appVersion: () => invoke<string>("app_version"),

  checkUpdate: () => invoke<UpdateInfo>("check_update"),
  downloadUpdate: (info: UpdateInfo) => invoke<string>("download_update", { info }),
};

export const events = {
  progress: "fdmx://progress",
  changed: "fdmx://changed",
  removed: "fdmx://removed",
  media: "fdmx://media",
  mediaRemoved: "fdmx://media-removed",
  chooseQuality: "fdmx://choose-quality",
  renameDownload: "fdmx://rename-download",
  notification: "fdmx://notification",
  openAdd: "fdmx://open-add",
  trayOpen: "fdmx://tray-open",
};
