import { create } from "zustand";
import { api } from "./api";
import type {
  ActiveProgress,
  AddDownloadRequest,
  Category,
  DetectedMedia,
  Download,
  HistoryEvent,
  MediaRequest,
  ProgressBatch,
  SchedulerTask,
  Settings,
  SystemInfo,
  ToolsStatus,
} from "./types";

export type PageKey =
  | "overview"
  | "all"
  | "downloading"
  | "seeding"
  | "completed"
  | "queued"
  | "paused"
  | "failed"
  | "video"
  | "audio"
  | "documents"
  | "archives"
  | "software"
  | "images"
  | "scheduler"
  | "history"
  | "settings"
  | "about";

export interface Toast {
  id: string;
  title: string;
  body?: string;
  tone: "info" | "success" | "error";
}

export interface RenameRequest {
  request: AddDownloadRequest;
  filename: string;
}

interface AppState {
  ready: boolean;
  bootError: string | null;
  page: PageKey;
  selectedCategory: string | null;
  downloads: Download[];
  active: Record<string, ActiveProgress>;
  totalSpeed: number;
  speedHistory: { t: number; v: number }[];
  info: SystemInfo | null;
  tools: ToolsStatus | null;
  toolsOpen: boolean;
  settings: Settings | null;
  categories: Category[];
  scheduler: SchedulerTask[];
  history: HistoryEvent[];
  detected: DetectedMedia[];
  addOpen: boolean;
  addPrefill: string;
  mediaRequest: MediaRequest | null;
  renameRequest: RenameRequest | null;
  toasts: Toast[];
  search: string;
  sort: "date" | "name" | "size" | "status";

  init: () => Promise<void>;
  setPage: (page: PageKey, category?: string | null) => void;
  setSearch: (value: string) => void;
  setSort: (value: AppState["sort"]) => void;
  setAddOpen: (open: boolean, prefill?: string) => void;
  openMedia: (req: MediaRequest) => void;
  closeMedia: () => void;
  openRename: (req: RenameRequest) => void;
  closeRename: () => void;
  refreshInfo: () => Promise<void>;
  refreshTools: () => Promise<ToolsStatus>;
  setToolsOpen: (open: boolean) => void;
  refreshDownloads: () => Promise<void>;
  refreshMedia: () => Promise<void>;
  refreshScheduler: () => Promise<void>;
  refreshHistory: () => Promise<void>;
  refreshCategories: () => Promise<void>;
  applyDownload: (download: Download) => void;
  removeDownload: (id: string) => void;
  applyProgress: (batch: ProgressBatch) => void;
  applyDetected: (media: DetectedMedia) => void;
  dropDetected: (url: string) => void;
  setSettings: (settings: Settings) => void;
  toast: (title: string, body?: string, tone?: Toast["tone"]) => void;
  dismissToast: (id: string) => void;
}

let speedFlush = 0;

export const useApp = create<AppState>((set, get) => ({
  ready: false,
  bootError: null,
  page: "overview",
  selectedCategory: null,
  downloads: [],
  active: {},
  totalSpeed: 0,
  speedHistory: [],
  info: null,
  tools: null,
  toolsOpen: false,
  settings: null,
  categories: [],
  scheduler: [],
  history: [],
  detected: [],
  addOpen: false,
  addPrefill: "",
  mediaRequest: null,
  renameRequest: null,
  toasts: [],
  search: "",
  sort: "date",

  init: async () => {
    try {
      const [downloads, info, settings, categories, scheduler, detected, history, tools] =
        await Promise.all([
          api.listDownloads(),
          api.info(),
          api.settings(),
          api.categories(),
          api.scheduler(),
          api.detectedMedia(),
          api.history(200),
          api.toolsStatus(),
        ]);
      set({
        downloads,
        info,
        tools,
        toolsOpen: !tools.allAvailable,
        settings,
        categories,
        scheduler,
        detected,
        history,
        ready: true,
        bootError: null,
      });
      applyTheme(settings);
    } catch (e) {
      set({ bootError: String(e), ready: true });
    }
  },

  setPage: (page, category = null) => {
    set({ page, selectedCategory: category, search: "" });
  },
  setSearch: (search) => set({ search }),
  setSort: (sort) => set({ sort }),
  setAddOpen: (addOpen, prefill = "") => set({ addOpen, addPrefill: prefill }),
  openMedia: (mediaRequest) => set({ mediaRequest }),
  closeMedia: () => set({ mediaRequest: null }),
  openRename: (renameRequest) => set({ renameRequest }),
  closeRename: () => set({ renameRequest: null }),

  refreshInfo: async () => {
    try {
      const info = await api.info();
      set({ info });
    } catch {
      /* ignore */
    }
  },
  refreshTools: async () => {
    try {
      const tools = await api.refreshTools();
      set({ tools, toolsOpen: !tools.allAvailable });
      void get().refreshInfo();
      return tools;
    } catch (e) {
      void get().toast("Could not check tools", String(e), "error");
      throw e;
    }
  },
  setToolsOpen: (toolsOpen) => set({ toolsOpen }),
  refreshDownloads: async () => {
    try {
      const downloads = await api.listDownloads();
      set({ downloads });
    } catch {
      /* ignore */
    }
  },
  refreshMedia: async () => {
    try {
      set({ detected: await api.detectedMedia() });
    } catch {
      /* ignore */
    }
  },
  refreshScheduler: async () => {
    try {
      set({ scheduler: await api.scheduler() });
    } catch {
      /* ignore */
    }
  },
  refreshHistory: async () => {
    try {
      set({ history: await api.history(300) });
    } catch {
      /* ignore */
    }
  },
  refreshCategories: async () => {
    try {
      set({ categories: await api.categories() });
    } catch {
      /* ignore */
    }
  },

  applyDownload: (download) => {
    const downloads = get().downloads.slice();
    const idx = downloads.findIndex((d) => d.id === download.id);
    if (idx >= 0) downloads[idx] = download;
    else downloads.unshift(download);
    set({ downloads });
    if (download.status !== "downloading" && download.status !== "seeding") {
      const active = { ...get().active };
      delete active[download.id];
      set({ active });
      void get().refreshInfo();
    }
  },

  removeDownload: (id) => {
    const active = { ...get().active };
    delete active[id];
    set({
      downloads: get().downloads.filter((d) => d.id !== id),
      active,
    });
    void get().refreshInfo();
  },

  applyProgress: (batch) => {
    const active: Record<string, ActiveProgress> = {};
    for (const item of batch.active) active[item.id] = item;
    set({ active, totalSpeed: batch.totalSpeed });
    const now = Date.now();
    if (now - speedFlush > 900) {
      speedFlush = now;
      const history = [...get().speedHistory, { t: now, v: batch.totalSpeed }].slice(-120);
      set({ speedHistory: history });
      const downloads = get().downloads.map((d) => {
        const a = active[d.id];
        if (!a) return d;
        return {
          ...d,
          downloadedBytes: a.downloaded,
          totalBytes: a.total || d.totalBytes,
          activeConnections: a.connections,
          peakSpeed: Math.max(d.peakSpeed, Math.round(a.peak)),
        };
      });
      set({ downloads });
    }
  },

  applyDetected: (media) =>
    set({
      detected: [media, ...get().detected.filter((m) => m.url !== media.url)].slice(0, 300),
    }),
  dropDetected: (url) => set({ detected: get().detected.filter((m) => m.url !== url) }),
  setSettings: (settings) => {
    set({ settings });
    applyTheme(settings);
  },

  toast: (title, body, tone = "info") => {
    const id = Math.random().toString(36).slice(2);
    set({ toasts: [...get().toasts, { id, title, body, tone }].slice(-4) });
    setTimeout(() => get().dismissToast(id), 4600);
  },
  dismissToast: (id) => set({ toasts: get().toasts.filter((t) => t.id !== id) }),
}));

export function applyTheme(settings: Settings | null) {
  if (!settings) return;
  const root = document.documentElement;
  const theme = settings.theme === "system"
    ? window.matchMedia("(prefers-color-scheme: light)").matches
      ? "light"
      : "dark"
    : settings.theme;
  root.dataset.theme = theme;
  if (settings.accent) {
    const rgb = hexToRgb(settings.accent);
    if (rgb) {
      root.style.setProperty("--accent", rgb);
      root.style.setProperty(
        "--accent-soft",
        `${Math.round(Number(rgb.split(" ")[0]) * 0.55 + 40)} ${Math.round(
          Number(rgb.split(" ")[1]) * 0.55 + 38,
        )} ${Math.round(Number(rgb.split(" ")[2]) * 0.55 + 46)}`,
      );
    }
  }
}

export function hexToRgb(hex: string): string | null {
  const clean = hex.replace("#", "").trim();
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) return null;
  const n = parseInt(clean, 16);
  return `${(n >> 16) & 255} ${(n >> 8) & 255} ${n & 255}`;
}


