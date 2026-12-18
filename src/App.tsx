import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { useShallow } from "zustand/react/shallow";
import { listen } from "@tauri-apps/api/event";
import { readText } from "@tauri-apps/plugin-clipboard-manager";
import { AlertTriangle, ClipboardPaste, Download as DownloadIcon, Loader2, RefreshCw, WifiOff, X } from "lucide-react";
import { useApp } from "./lib/store";
import { api, events } from "./lib/api";
import { isTauri } from "./lib/tauri";
import type { DetectedMedia, Download, MediaRequest, ProgressBatch } from "./lib/types";
import type { RenameRequest } from "./lib/store";
import { Logo } from "./components/Brand";
import { Sidebar } from "./components/Sidebar";
import { TitleBar } from "./components/TitleBar";
import { Toasts } from "./components/UI";
import { AddDownloadModal } from "./components/AddDownloadModal";
import { MediaQualityModal } from "./components/MediaQualityModal";
import { RenameDownloadModal } from "./components/RenameDownloadModal";
import { MissingToolsModal } from "./components/MissingToolsModal";
import { OverviewPage } from "./pages/Overview";
import { DownloadsPage } from "./pages/DownloadsPage";
import { VideosPage } from "./pages/VideosPage";
import { SchedulerPage } from "./pages/SchedulerPage";
import { HistoryPage } from "./pages/HistoryPage";
import { SettingsPage } from "./pages/SettingsPage";
import { AboutPage } from "./pages/AboutPage";

function Splash() {
  return (
    <motion.div
      className="fixed inset-0 z-[100] flex flex-col items-center justify-center bg-[#06080c]"
      initial={{ opacity: 1 }}
      exit={{ opacity: 0, scale: 1.015 }}
      transition={{ duration: 0.45, ease: [0.22, 1, 0.36, 1] }}
    >
      <div className="pointer-events-none absolute inset-0 bg-[radial-gradient(700px_400px_at_50%_35%,rgba(124,92,255,0.18),transparent_70%)]" />
      <motion.div
        initial={{ opacity: 0, y: 14, scale: 0.98 }}
        animate={{ opacity: 1, y: 0, scale: 1 }}
        transition={{ duration: 0.6, ease: [0.22, 1, 0.36, 1] }}
        className="relative flex flex-col items-center"
      >
        <Logo size={84} className="drop-shadow-[0_24px_60px_rgba(124,92,255,0.45)]" />
        <div className="mt-5 font-display text-[20px] font-semibold tracking-[0.16em] text-white">
          FAHIM DOWNLOAD
        </div>
        <div className="mt-1 text-[10px] font-semibold uppercase tracking-[0.42em] text-[#9d8cff]">
          Manager
        </div>
        <div className="mt-3 text-[9px] font-medium uppercase tracking-[0.3em] text-white/35">
          Developed by MH Fahim
        </div>
        <div className="mt-8 h-[2px] w-[180px] overflow-hidden rounded-full bg-white/10">
          <motion.div
            className="h-full rounded-full bg-gradient-to-r from-[#7c5cff] via-[#a78bfa] to-[#22d3ee]"
            initial={{ x: "-100%" }}
            animate={{ x: "100%" }}
            transition={{ duration: 1.15, repeat: Infinity, ease: "easeInOut" }}
          />
        </div>
        <div className="mt-3 text-[9.5px] text-white/30">Starting local engine…</div>
      </motion.div>
    </motion.div>
  );
}

function BootError({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <div className="flex h-full flex-col items-center justify-center bg-[var(--bg)] px-8 text-center">
      <div className="flex h-14 w-14 items-center justify-center rounded-2xl border border-rose-400/30 bg-rose-500/10 text-rose-300">
        {isTauri() ? <AlertTriangle size={24} /> : <WifiOff size={24} />}
      </div>
      <h1 className="mt-4 font-display text-[16px] font-semibold text-[var(--text)]">
        {isTauri() ? "The engine could not start" : "Desktop engine not detected"}
      </h1>
      <p className="mt-1.5 max-w-md text-[11.5px] leading-relaxed text-muted">
        {isTauri()
          ? "FDMX could not connect to its local engine. This is usually temporary — try again."
          : "You are viewing the interface outside the desktop shell. Run the Tauri app to use the download engine."}
      </p>
      <pre className="mt-3 max-h-32 max-w-lg overflow-auto rounded-lg border border-[var(--border)] bg-[var(--panel)] px-3 py-2 text-left text-[10px] text-subtle">
        {message}
      </pre>
      <button className="btn btn-primary mt-4" onClick={onRetry}>
        <RefreshCw size={13} /> Retry
      </button>
    </div>
  );
}

export default function App() {
  const {
    page,
    ready,
    bootError,
    init,
    applyDownload,
    removeDownload,
    applyProgress,
    applyDetected,
    dropDetected,
    setAddOpen,
    setPage,
    openMedia,
    openRename,
    toast,
    refreshInfo,
    refreshDownloads,
    refreshMedia,
    refreshHistory,
    refreshScheduler,
  } = useApp(
    useShallow((s) => ({
      page: s.page,
      ready: s.ready,
      bootError: s.bootError,
      init: s.init,
      applyDownload: s.applyDownload,
      removeDownload: s.removeDownload,
      applyProgress: s.applyProgress,
      applyDetected: s.applyDetected,
      dropDetected: s.dropDetected,
      setAddOpen: s.setAddOpen,
      setPage: s.setPage,
      openMedia: s.openMedia,
      openRename: s.openRename,
      toast: s.toast,
      refreshInfo: s.refreshInfo,
      refreshDownloads: s.refreshDownloads,
      refreshMedia: s.refreshMedia,
      refreshHistory: s.refreshHistory,
      refreshScheduler: s.refreshScheduler,
    })),
  );
  const selectedCategory = useApp((s) => s.selectedCategory);
  const settings = useApp((s) => s.settings);
  const [splash, setSplash] = useState(true);
  const [clipboardLink, setClipboardLink] = useState<string | null>(null);
  const started = useRef(false);
  const updateChecked = useRef(false);

  useEffect(() => {
    if (started.current) return;
    started.current = true;
    void init();
  }, [init]);

  useEffect(() => {
    const timer = setTimeout(() => setSplash(false), 1500);
    return () => clearTimeout(timer);
  }, []);

  useEffect(() => {
    if (!ready || !isTauri()) return;
    const unlisteners: (() => void)[] = [];
    let disposed = false;
    const attach = async () => {
      const subs = await Promise.all([
        listen<ProgressBatch>(events.progress, (e) => applyProgress(e.payload)),
        listen<Download>(events.changed, (e) => applyDownload(e.payload)),
        listen<{ id: string }>(events.removed, (e) => removeDownload(e.payload.id)),
        listen<DetectedMedia>(events.media, (e) => {
          applyDetected(e.payload);
          toast(
            "Media detected",
            e.payload.title || e.payload.url.slice(0, 60),
            "info",
          );
        }),
        listen<{ url: string }>(events.mediaRemoved, (e) => dropDetected(e.payload.url)),
        listen<{ title: string; body: string }>(events.notification, (e) =>
          toast(e.payload.title, e.payload.body, "info"),
        ),
        listen<{ url?: string }>(events.openAdd, (e) => {
          setPage("overview");
          setAddOpen(true, e.payload?.url);
        }),
        listen<MediaRequest>(events.chooseQuality, (e) => openMedia(e.payload)),
        listen<RenameRequest>(events.renameDownload, (e) => {
          setPage("overview");
          openRename(e.payload);
        }),
        listen(events.trayOpen, () => setPage("overview")),
      ]);
      if (disposed) {
        subs.forEach((un) => un());
        return;
      }
      unlisteners.push(...subs);
    };
    void attach().catch(() => undefined);
    return () => {
      disposed = true;
      unlisteners.forEach((un) => un());
    };
  }, [ready, applyProgress, applyDownload, removeDownload, applyDetected, dropDetected, setAddOpen, setPage, openMedia, openRename, toast]);

  useEffect(() => {
    if (!ready) return;
    const timer = setInterval(() => {
      void refreshInfo();
      void refreshDownloads();
    }, 20_000);
    return () => clearInterval(timer);
  }, [ready, refreshInfo, refreshDownloads]);

  useEffect(() => {
    if (!ready) return;
    const onFocus = () => {
      void refreshDownloads();
      void refreshMedia();
      void refreshHistory();
      void refreshScheduler();
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [ready, refreshDownloads, refreshMedia, refreshHistory, refreshScheduler]);

  useEffect(() => {
    if (!ready || !settings?.clipboardMonitor || !isTauri()) {
      setClipboardLink(null);
      return;
    }
    let disposed = false;
    let last = "";
    let primed = false;
    const poll = async () => {
      if (disposed || !document.hasFocus()) return;
      try {
        const text = (await readText()).trim();
        if (!primed) {
          primed = true;
          last = text;
          return;
        }
        if (!text || text === last) return;
        last = text;
        if (/^https?:\/\/\S+$/i.test(text) && !/\s/.test(text)) {
          setClipboardLink(text);
        }
      } catch {
        // Clipboard access can be denied by the webview; monitoring stays silent.
      }
    };
    void poll();
    const timer = setInterval(() => void poll(), 1800);
    return () => {
      disposed = true;
      clearInterval(timer);
    };
  }, [ready, settings?.clipboardMonitor]);

  useEffect(() => {
    if (!ready || !isTauri() || !settings?.autoUpdateCheck || updateChecked.current) return;
    updateChecked.current = true;
    void api
      .checkUpdate()
      .then((info) => {
        if (info.available) {
          toast(
            `FDMX ${info.latest} is available`,
            "Open Settings → Updates to download the verified installer.",
            "info",
          );
        }
      })
      .catch(() => undefined);
  }, [ready, settings?.autoUpdateCheck, toast]);

  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "n") {
        e.preventDefault();
        setAddOpen(true);
      }
      if ((e.ctrlKey || e.metaKey) && e.key === ",") {
        e.preventDefault();
        setPage("settings");
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [setAddOpen, setPage]);

  if (!ready) {
    return (
      <div className="flex h-full flex-col items-center justify-center bg-[var(--bg)] text-[var(--text)]">
        <Logo size={56} />
        <div className="mt-4 flex items-center gap-2 text-[11px] text-subtle">
          <Loader2 size={13} className="animate-spin accent-text" />
          Loading your library…
        </div>
      </div>
    );
  }

  if (bootError) {
    return (
      <BootError
        message={bootError}
        onRetry={() => {
          void init();
        }}
      />
    );
  }

  const content = (() => {
    switch (page) {
      case "overview":
        return <OverviewPage />;
      case "video":
        return <VideosPage />;
      case "scheduler":
        return <SchedulerPage />;
      case "history":
        return <HistoryPage />;
      case "settings":
        return <SettingsPage />;
      case "about":
        return <AboutPage />;
      default:
        return <DownloadsPage page={page} />;
    }
  })();

  return (
    <div className="app-bg flex h-full flex-col text-[var(--text)]">
      <TitleBar />
      <div className="flex min-h-0 flex-1">
        <Sidebar />
        <main className="min-w-0 flex-1 overflow-y-auto">
          <div key={`${page}:${selectedCategory ?? ""}`} className="fade-in mx-auto w-full max-w-[1180px] px-5 pb-8 pt-5">
            {content}
          </div>
        </main>
      </div>
      <AddDownloadModal />
      <MediaQualityModal />
      <RenameDownloadModal />
      <MissingToolsModal />
      <AnimatePresence>
        {clipboardLink && (
          <motion.div
            initial={{ opacity: 0, y: 12, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 8, scale: 0.98 }}
            className="fixed bottom-4 left-[250px] z-40 flex max-w-[480px] items-center gap-2.5 rounded-xl border border-[rgb(var(--accent)/0.35)] bg-[var(--panel-solid)] px-3 py-2.5 shadow-2xl"
          >
            <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-[rgb(var(--accent)/0.14)] text-[rgb(var(--accent))]">
              <ClipboardPaste size={15} />
            </div>
            <div className="min-w-0 flex-1">
              <div className="text-[11.5px] font-semibold text-[var(--text)]">Download link copied</div>
              <div className="truncate text-[10px] text-subtle">{clipboardLink}</div>
            </div>
            <button
              className="btn btn-primary h-7 shrink-0 px-2.5 text-[10.5px]"
              onClick={() => {
                setAddOpen(true, clipboardLink);
                setClipboardLink(null);
              }}
            >
              <DownloadIcon size={12} /> Add
            </button>
            <button className="icon-btn h-7 w-7 shrink-0" onClick={() => setClipboardLink(null)} aria-label="Dismiss">
              <X size={12} />
            </button>
          </motion.div>
        )}
      </AnimatePresence>
      <Toasts />
      <AnimatePresence>{splash && <Splash />}</AnimatePresence>
    </div>
  );
}

