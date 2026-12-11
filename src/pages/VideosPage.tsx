import { useEffect, useMemo, useState } from "react";
import {
  Clapperboard,
  Copy,
  Download,
  Film,
  Globe,
  Link2,
  Music2,
  Plus,
  ScanSearch,
  Trash2,
  X,
} from "lucide-react";
import { useShallow } from "zustand/react/shallow";
import { api } from "../lib/api";
import { useApp } from "../lib/store";
import { bytes, duration, hostname, timeAgo } from "../lib/format";
import { DownloadList } from "../components/Downloads";
import { EmptyState, PageHeader } from "../components/UI";

export function VideosPage() {
  const { downloads, detected, setAddOpen, openMedia, refreshMedia, toast, setPage } = useApp(
    useShallow((s) => ({
      downloads: s.downloads,
      detected: s.detected,
      setAddOpen: s.setAddOpen,
      openMedia: s.openMedia,
      refreshMedia: s.refreshMedia,
      toast: s.toast,
      setPage: s.setPage,
    })),
  );
  const [registered, setRegistered] = useState<boolean | null>(null);

  useEffect(() => {
    void refreshMedia();
    api
      .integrationStatus()
      .then((s) => setRegistered(s.registered))
      .catch(() => setRegistered(null));
  }, [refreshMedia]);

  const videos = useMemo(
    () => downloads.filter((d) => d.category === "Videos").sort((a, b) => b.createdAt.localeCompare(a.createdAt)),
    [downloads],
  );

  const dismiss = async (url: string) => {
    try {
      await api.removeDetected(url);
      useApp.setState((s) => ({ detected: s.detected.filter((m) => m.url !== url) }));
    } catch (e) {
      toast("Could not dismiss", String(e), "error");
    }
  };

  const clearAll = async () => {
    try {
      await api.clearDetected();
      useApp.setState({ detected: [] });
      toast("Detected media cleared", undefined, "success");
    } catch (e) {
      toast("Could not clear", String(e), "error");
    }
  };

  return (
    <div className="space-y-5">
      <PageHeader
        eyebrow="Media"
        title="Video Downloads"
        description="Detected streams from your browser and everything saved in your video library."
        actions={
          <>
            <button className="btn" onClick={() => setPage("settings")}>
              <Globe size={13} /> Browser integration
            </button>
            <button className="btn btn-primary" onClick={() => setAddOpen(true)}>
              <Plus size={14} /> Add video
            </button>
          </>
        }
      />

      <div className="panel overflow-hidden">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] px-4 py-3">
          <div className="flex items-center gap-2">
            <ScanSearch size={14} className="accent-text" />
            <span className="text-[12px] font-semibold text-[var(--text)]">Detected media</span>
            <span className="chip px-1.5 py-0 text-[9.5px]">{detected.length}</span>
            <span
              className={`inline-flex items-center gap-1 text-[10px] ${
                registered ? "text-emerald-300" : "text-amber-300"
              }`}
            >
              <span className={`h-1.5 w-1.5 rounded-full ${registered ? "bg-emerald-400" : "bg-amber-400"}`} />
              {registered ? "extension connected" : "extension not registered"}
            </span>
          </div>
          <div className="flex items-center gap-1.5">
            <button
              className="btn h-7 px-2 text-[10.5px]"
              onClick={() => {
                const url = window.prompt("Paste a media page or stream URL to inspect:");
                if (url && /^https?:\/\//i.test(url.trim())) {
                  openMedia({ url: url.trim() });
                }
              }}
            >
              <Link2 size={11} /> Inspect URL
            </button>
            {detected.length > 0 && (
              <button className="btn btn-ghost h-7 px-2 text-[10.5px]" onClick={() => void clearAll()}>
                <Trash2 size={11} /> Clear
              </button>
            )}
          </div>
        </div>

        {detected.length === 0 ? (
          <div className="flex flex-col items-center justify-center px-6 py-10 text-center">
            <div className="flex h-12 w-12 items-center justify-center rounded-2xl border border-[var(--border)] bg-[var(--panel-strong)] text-muted">
              <Clapperboard size={20} />
            </div>
            <h3 className="mt-3 text-[13px] font-semibold text-[var(--text)]">No media detected yet</h3>
            <p className="mt-1 max-w-md text-[11.5px] leading-relaxed text-muted">
              Install the FDMX browser extension and play a video — HLS, DASH and direct media links will
              appear here automatically with quality options.
            </p>
            <button className="btn mt-3 h-7 px-3 text-[11px]" onClick={() => setPage("settings")}>
              Set up browser integration
            </button>
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-3 p-3 sm:grid-cols-2 xl:grid-cols-3">
            {detected.map((m) => (
              <div
                key={m.url}
                className="group relative overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--panel)] transition-all hover:border-[var(--border-strong)]"
              >
                <div className="relative aspect-video w-full overflow-hidden bg-gradient-to-br from-slate-800/60 via-slate-900/70 to-black">
                  {m.thumbnail ? (
                    <img src={m.thumbnail} alt="" className="h-full w-full object-cover" loading="lazy" />
                  ) : (
                    <div className="flex h-full w-full items-center justify-center">
                      <Film size={26} className="text-white/20" />
                    </div>
                  )}
                  <div className="absolute left-2 top-2 flex items-center gap-1">
                    <span className="rounded-md bg-black/55 px-1.5 py-0.5 text-[9px] font-semibold uppercase tracking-wider text-white backdrop-blur">
                      {m.kind || "media"}
                    </span>
                    {m.duration ? (
                      <span className="rounded-md bg-black/55 px-1.5 py-0.5 text-[9px] font-medium text-white/90 backdrop-blur">
                        {duration(m.duration)}
                      </span>
                    ) : null}
                    {m.height ? (
                      <span className="rounded-md bg-black/55 px-1.5 py-0.5 text-[9px] font-medium text-white/90 backdrop-blur">
                        {m.height}p
                      </span>
                    ) : null}
                  </div>
                  <button
                    className="absolute right-1.5 top-1.5 rounded-md bg-black/50 p-1 text-white/70 opacity-0 backdrop-blur transition-opacity hover:text-white group-hover:opacity-100"
                    onClick={() => void dismiss(m.url)}
                    title="Dismiss"
                  >
                    <X size={12} />
                  </button>
                  <button
                    className="absolute inset-0 flex items-center justify-center opacity-0 transition-opacity group-hover:opacity-100"
                    onClick={() =>
                      openMedia({ url: m.url, title: m.title ?? undefined, pageUrl: m.pageUrl ?? undefined, referer: m.pageUrl ?? undefined })
                    }
                  >
                    <span className="flex h-11 w-11 items-center justify-center rounded-full bg-white/15 ring-1 ring-white/30 backdrop-blur-md">
                      <Download size={17} className="text-white" />
                    </span>
                  </button>
                </div>
                <div className="p-2.5">
                  <div className="truncate text-[11.5px] font-medium text-[var(--text)]" title={m.title || m.url}>
                    {m.title || m.url.split("/").pop() || "Untitled media"}
                  </div>
                  <div className="mt-0.5 flex items-center gap-1.5 text-[9.5px] text-subtle">
                    <span className="truncate">{hostname(m.pageUrl || m.url)}</span>
                    <span>•</span>
                    <span>{m.size ? bytes(m.size) : m.mime || "stream"}</span>
                    <span>•</span>
                    <span>{timeAgo(m.detectedAt)}</span>
                  </div>
                  <div className="mt-2 flex items-center gap-1.5">
                    <button
                      className="btn btn-primary h-6 flex-1 gap-1 px-2 text-[10px]"
                      onClick={() =>
                        openMedia({ url: m.url, title: m.title ?? undefined, pageUrl: m.pageUrl ?? undefined, referer: m.pageUrl ?? undefined })
                      }
                    >
                      <Download size={10} /> Choose quality
                    </button>
                    <button
                      className="btn h-6 px-2 text-[10px]"
                      title="Copy stream URL"
                      onClick={() => {
                        void navigator.clipboard.writeText(m.url);
                        toast("Stream URL copied", undefined, "success");
                      }}
                    >
                      <Copy size={10} />
                    </button>
                  </div>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      <div className="panel overflow-hidden">
        <div className="flex items-center justify-between border-b border-[var(--border)] px-4 py-3">
          <div className="flex items-center gap-2">
            {videos.length > 0 ? <Film size={14} className="text-sky-300" /> : <Music2 size={14} className="text-subtle" />}
            <span className="text-[12px] font-semibold text-[var(--text)]">Saved videos</span>
            <span className="chip px-1.5 py-0 text-[9.5px]">{videos.length}</span>
          </div>
          <button className="text-[10.5px] font-medium accent-text hover:underline" onClick={() => setPage("all", "Videos")}>
            Category view
          </button>
        </div>
        {videos.length > 0 ? (
          <DownloadList items={videos} />
        ) : (
          <EmptyState
            icon={<Film size={18} />}
            title="No videos saved yet"
            body="Download a detected stream or add a video URL to populate your library."
            action={
              <button className="btn btn-primary" onClick={() => setAddOpen(true)}>
                <Plus size={14} /> Add video
              </button>
            }
          />
        )}
      </div>
    </div>
  );
}
