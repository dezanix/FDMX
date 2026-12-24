import { create } from "zustand";
import { api } from "./api";
import type {
  ActiveProgress,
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

const DEFAULT_ACCENT = "#9becce";
const LEGACY_DEFAULT_ACCENT = "#7c5cff";
const ACCENT_VARIABLES = [
  "--primary",
  "--primary-rgb",
  "--primary-hover",
  "--primary-strong",
  "--primary-soft",
  "--primary-border",
  "--focus-ring",
  "--accent",
  "--accent-soft",
];

let systemThemeQuery: MediaQueryList | null = null;

function parseHex(hex: string): { r: number; g: number; b: number } | null {
  const clean = hex.replace("#", "").trim();
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) return null;
  const n = parseInt(clean, 16);
  return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255 };
}

function hex(value: { r: number; g: number; b: number }): string {
  const part = (n: number) => Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, "0");
  return `#${part(value.r)}${part(value.g)}${part(value.b)}`;
}

function mix(value: { r: number; g: number; b: number }, target: { r: number; g: number; b: number }, amount: number) {
  return {
    r: value.r * (1 - amount) + target.r * amount,
    g: value.g * (1 - amount) + target.g * amount,
    b: value.b * (1 - amount) + target.b * amount,
  };
}

function triplet(value: { r: number; g: number; b: number }): string {
  return `${Math.round(value.r)} ${Math.round(value.g)} ${Math.round(value.b)}`;
}

function bindSystemTheme() {
  if (typeof window === "undefined" || systemThemeQuery) return;
  systemThemeQuery = window.matchMedia("(prefers-color-scheme: dark)");
  const sync = () => {
    const current = useApp.getState().settings;
    if (current?.theme === "system") applyTheme(current);
  };
  if (systemThemeQuery.addEventListener) systemThemeQuery.addEventListener("change", sync);
  else systemThemeQuery.addListener(sync);
}

function applyAccent(accent: string | null | undefined, theme: "light" | "dark") {
  const root = document.documentElement;
  const normalized = accent?.trim().toLowerCase();
  if (!normalized || normalized === LEGACY_DEFAULT_ACCENT) {
    ACCENT_VARIABLES.forEach((name) => root.style.removeProperty(name));
    return;
  }
  const parsed = parseHex(normalized);
  if (!parsed) {
    ACCENT_VARIABLES.forEach((name) => root.style.removeProperty(name));
    return;
  }
  const white = { r: 255, g: 255, b: 255 };
  const darkBg = { r: 23, g: 27, b: 25 };
  const hover = theme === "dark" ? mix(parsed, white, 0.14) : mix(parsed, { r: 0, g: 0, b: 0 }, 0.07);
  const strong = theme === "dark" ? mix(parsed, white, 0.18) : mix(parsed, { r: 0, g: 0, b: 0 }, 0.22);
  const soft = theme === "dark" ? mix(parsed, darkBg, 0.84) : mix(parsed, white, 0.78);
  const border = theme === "dark" ? mix(parsed, darkBg, 0.68) : mix(parsed, white, 0.52);

  root.style.setProperty("--primary", hex(parsed));
  root.style.setProperty("--primary-rgb", triplet(parsed));
  root.style.setProperty("--primary-hover", hex(hover));
  root.style.setProperty("--primary-strong", hex(strong));
  root.style.setProperty("--primary-soft", hex(soft));
  root.style.setProperty("--primary-border", hex(border));
  root.style.setProperty("--focus-ring", normalized);
  root.style.setProperty("--accent", triplet(parsed));
  root.style.setProperty("--accent-soft", triplet(soft));
}

export function applyTheme(settings: Settings | null) {
  if (!settings || typeof document === "undefined") return;
  bindSystemTheme();
  const root = document.documentElement;
  const preference = settings.theme === "light" || settings.theme === "dark" ? settings.theme : "system";
  const dark = preference === "dark" || (preference === "system" && !!systemThemeQuery?.matches);
  const theme: "light" | "dark" = dark ? "dark" : "light";
  root.dataset.theme = theme;
  root.style.colorScheme = theme;
  try {
    localStorage.setItem("fdmx-theme", preference);
  } catch {
    // Storage can be unavailable in restricted webviews; the theme still applies.
  }
  const meta = document.querySelector('meta[name="theme-color"]');
  if (meta) meta.setAttribute("content", theme === "dark" ? "#171B19" : "#F2F1EC");
  applyAccent(settings.accent?.toLowerCase() === DEFAULT_ACCENT ? null : settings.accent, theme);
}

export function hexToRgb(value: string): string | null {
  const parsed = parseHex(value);
  return parsed ? triplet(parsed) : null;
}