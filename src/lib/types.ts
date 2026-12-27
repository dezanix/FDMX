export type DownloadStatus =
  | "queued"
  | "downloading"
  | "seeding"
  | "paused"
  | "completed"
  | "failed"
  | "cancelled";

export type DownloadKind = "http" | "hls" | "dash" | "site" | "torrent";

export interface Download {
  id: string;
  url: string;
  finalUrl?: string | null;
  filename: string;
  directory: string;
  filePath?: string | null;
  tempPath?: string | null;
  category: string;
  kind: DownloadKind;
  status: DownloadStatus;
  totalBytes: number;
  downloadedBytes: number;
  resumable: boolean;
  connections: number;
  activeConnections: number;
  priority: number;
  speedLimit?: number | null;
  maxConnections?: number | null;
  mimeType?: string | null;
  etag?: string | null;
  lastModified?: string | null;
  checksumAlgorithm?: string | null;
  checksumExpected?: string | null;
  checksumActual?: string | null;
  error?: string | null;
  retryCount: number;
  createdAt: string;
  startedAt?: string | null;
  completedAt?: string | null;
  updatedAt: string;
  peakSpeed: number;
  meta?: Record<string, unknown> | null;
}

export interface Segment {
  id: number;
  downloadId: string;
  idx: number;
  start: number;
  end: number;
  downloaded: number;
  status: string;
}

export interface ChecksumSpec {
  algorithm: string;
  expected: string;
}

export interface AddDownloadRequest {
  url: string;
  filename?: string;
  filenameSource?: string;
  verify?: boolean;
  directory?: string;
  category?: string;
  priority?: number;
  connections?: number;
  speedLimit?: number;
  headers?: Record<string, string>;
  cookies?: string;
  userAgent?: string;
  username?: string;
  password?: string;
  checksum?: ChecksumSpec;
  kind?: string;
  title?: string;
  startNow?: boolean;
  allowDuplicate?: boolean;
  referer?: string;
  variantId?: string;
  sourcePage?: string;
  format?: string;
  audioOnly?: boolean;
  torrentData?: string;
  torrentName?: string;
}

export interface TorrentFile {
  index: number;
  name: string;
  length: number;
  downloaded: number;
  selected: boolean;
}

export interface TorrentFileChoice {
  name: string;
  size: number;
  data: string;
}

export interface ActiveProgress {
  id: string;
  downloaded: number;
  total: number;
  speed: number;
  average: number;
  peak: number;
  connections: number;
  eta: number | null;
  segmentsDone: number;
  segmentsTotal: number;
  uploaded: number;
  uploadSpeed: number;
  peers: number;
  seeders: number;
  ratio: number;
  torrent: boolean;
  seeding: boolean;
}

export interface ProgressBatch {
  active: ActiveProgress[];
  totalSpeed: number;
  totalDownloaded: number;
  timestamp: number;
}

export interface MediaVariant {
  id: string;
  label: string;
  url: string;
  height?: number | null;
  width?: number | null;
  bandwidth?: number | null;
  codecs?: string | null;
  audioOnly: boolean;
  container?: string | null;
}

export interface MediaProbe {
  title?: string | null;
  kind: string;
  url: string;
  variants: MediaVariant[];
  drm: boolean;
  note?: string | null;
  durationSecs?: number | null;
  sourcePage?: string | null;
}

export interface DetectedMedia {
  id: string;
  url: string;
  pageUrl?: string | null;
  title?: string | null;
  thumbnail?: string | null;
  mime?: string | null;
  kind: string;
  size?: number | null;
  width?: number | null;
  height?: number | null;
  duration?: number | null;
  hasAudio?: boolean | null;
  browser?: string | null;
  detectedAt: string;
}

export interface Category {
  id: string;
  name: string;
  extensions: string[];
  directory?: string | null;
  builtin: boolean;
}

export type SchedulerKind = "startAt" | "pauseAt" | "dailyWindow" | "speedWindow";

export interface SchedulerTask {
  id: string;
  name: string;
  kind: SchedulerKind;
  enabled: boolean;
  at?: string | null;
  startTime?: string | null;
  endTime?: string | null;
  speedLimit?: number | null;
  nextRun?: string | null;
  lastRun?: string | null;
  payload: Record<string, string>;
  createdAt: string;
}

export interface HistoryEvent {
  id: number;
  downloadId?: string | null;
  event: string;
  detail?: string | null;
  at: string;
}

export interface NotificationSettings {
  enabled: boolean;
  onStarted: boolean;
  onCompleted: boolean;
  onFailed: boolean;
  onScheduled: boolean;
  sound: boolean;
}

export interface MediaRequest {
  url: string;
  title?: string;
  pageUrl?: string;
  referer?: string;
  directory?: string;
  filename?: string;
  cookies?: string;
  userAgent?: string;
  headers?: Record<string, string>;
  category?: string;
  priority?: number;
  startNow?: boolean;
}

export interface Settings {
  theme: "dark" | "light" | "system" | string;
  accent: string;
  language: string;
  downloadDir: string;
  askVideoQuality: boolean;
  clipboardMonitor: boolean;
  autoUpdateCheck: boolean;
  simultaneousDownloads: number;
  maxConnections: number;
  defaultPriority: number;
  maxRetries: number;
  autoCategorize: boolean;
  resumeOnStart: boolean;
  connectionTimeoutSecs: number;
  globalSpeedLimit: number;
  perDownloadLimit: number;
  proxy: string;
  userAgent: string;
  launchOnStartup: boolean;
  minimizeToTray: boolean;
  startupBehavior: string;
  floatingButton: boolean;
  mediaDetection: boolean;
  contextMenu: boolean;
  notifications: NotificationSettings;
  traySpeed: boolean;
  autoRemux: boolean;
  torrentSeedAfterComplete: boolean;
  torrentSeedRatio: number;
  torrentPort: number;
  torrentUpnp: boolean;
  torrentPeerLimit: number;
  extensionIds: string[];
  confirmOnExit: boolean;
  diagnostics: boolean;
}

export interface SystemInfo {
  version: string;
  downloadDir: string;
  freeSpace: number;
  totalDownloaded: number;
  completedCount: number;
  activeCount: number;
  failedCount: number;
  totalFiles: number;
  ffmpegAvailable: boolean;
  ffmpegPath?: string | null;
  ytdlpAvailable: boolean;
  ytdlpPath?: string | null;
  platform: string;
}

export interface ToolInfo {
  name: string;
  available: boolean;
  path?: string | null;
  version?: string | null;
  installCommand: string;
}

export interface ToolsStatus {
  ffmpeg: ToolInfo;
  ytDlp: ToolInfo;
  allAvailable: boolean;
}

export interface UpdateInfo {
  current: string;
  latest: string;
  available: boolean;
  url: string;
  notes: string;
  publishedAt?: string | null;
  assetName?: string | null;
  assetUrl?: string | null;
  assetSize?: number | null;
  checksumUrl?: string | null;
}

export interface IntegrationStatus {
  browsers: {
    id: string;
    browser: string;
    extensionId?: string | null;
    nativeHostRegistered: boolean;
    enabled: boolean;
    lastSeen?: string | null;
  }[];
  registered: boolean;
  hostPath: string;
  extensionId: string;
  firefoxId: string;
}
