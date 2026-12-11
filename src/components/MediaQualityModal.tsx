import { useEffect, useMemo, useState } from "react";
import { AlertTriangle, Check, Clapperboard, Download, FolderOpen, Loader2, Music2, ShieldAlert, Sparkles } from "lucide-react";

import { useShallow } from "zustand/react/shallow";
import { api } from "../lib/api";
import { useApp } from "../lib/store";
import { duration } from "../lib/format";
import type { MediaProbe, MediaVariant } from "../lib/types";
import { Modal, ProgressBar } from "./UI";

function qualityLabel(v: MediaVariant): string {
  if (v.audioOnly) return "Audio only";
  const height = v.height ?? 0;
  const size = Math.max(height, v.width ?? 0);
  if (size >= 3840) return `4K · ${height || size}p`;
  if (size >= 2560) return `2K · ${height || size}p`;
  if (size >= 1920) return `Full HD · ${height || size}p`;
  if (size >= 1280) return `HD · ${height || size}p`;
  if (size >= 854) return `SD · ${height || size}p`;
  if (height) return `${height}p`;
  if (v.label) return v.label;
  return "Default quality";
}

export function MediaQualityModal() {
  const { request, closeMedia, settings, toast, refreshDownloads, refreshMedia } = useApp(
    useShallow((s) => ({
      request: s.mediaRequest,
      closeMedia: s.closeMedia,
      settings: s.settings,
      toast: s.toast,
      refreshDownloads: s.refreshDownloads,
      refreshMedia: s.refreshMedia,
    })),
  );
  const [probe, setProbe] = useState<MediaProbe | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [directory, setDirectory] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (request) setDirectory(request.directory || settings?.downloadDir || "");
  }, [request, settings?.downloadDir]);

  useEffect(() => {
    if (!request) {
      setProbe(null);
      setError(null);
      setSelected(null);
      return;
    }
    let cancelled = false;
    setProbe(null);
    setError(null);
    setBusy(true);
    api
      .probeMedia(
        request.url,
        request.title,
        request.pageUrl,
        request.headers,
        request.cookies,
        request.referer,
        request.userAgent,
      )
      .then((p) => {
        if (cancelled) return;
        setProbe(p);
        const best =
          p.variants
            .filter((v) => !v.audioOnly)
            .sort((a, b) => (b.height ?? 0) - (a.height ?? 0) || (b.bandwidth ?? 0) - (a.bandwidth ?? 0))[0] ??
          p.variants[0];
        setSelected(best?.id ?? null);
      })
      .catch((e) => !cancelled && setError(String(e)))
      .finally(() => !cancelled && setBusy(false));
    return () => {
      cancelled = true;
    };
  }, [request]);

  const variants = useMemo(() => {
    if (!probe) return [];
    return [...probe.variants].sort(
      (a, b) => Number(a.audioOnly) - Number(b.audioOnly) || (b.height ?? 0) - (a.height ?? 0),
    );
  }, [probe]);

  const chosen = variants.find((v) => v.id === selected);

  const browse = async () => {
    try {
      const picked = await api.pickDirectory();
      if (picked) setDirectory(picked);
    } catch (e) {
      toast("Could not open folder picker", String(e), "error");
    }
  };

  const download = async () => {
    if (!request || !probe || !chosen) return;
    if (probe.drm) {
      toast("DRM protected", "This stream is encrypted with DRM and cannot be downloaded.", "error");
      return;
    }
    const target = directory.trim() || settings?.downloadDir || undefined;
    if (!target) {
      toast("Choose a folder", "Select where the file should be saved.", "error");
      return;
    }
    setBusy(true);
    try {
      if (probe.kind === "site") {
        await api.addDownload({
          url: probe.url || request.url,
          kind: "site",
          format: chosen.id,
          audioOnly: chosen.audioOnly,
          title: probe.title || request.title || chosen.label,
          filename: request.filename?.trim() ? request.filename : undefined,
          sourcePage: probe.sourcePage || request.pageUrl,
          referer: request.referer,
          directory: target,
          cookies: request.cookies,
          userAgent: request.userAgent,
          headers: request.headers,
          category: chosen.audioOnly ? "Music" : request.category,
          priority: request.priority,
          startNow: request.startNow ?? true,
        });
      } else {
        await api.addMediaDownload({
          url: probe.url || request.url,
          variantId: chosen.id,
          kind: probe.kind,
          title: probe.title || request.title || chosen.label,
          pageUrl: probe.sourcePage || request.pageUrl,
          referer: request.referer,
          directory: target,
        });
      }
      toast(
        "Added to downloads",
        `${probe.title || chosen.label} · ${qualityLabel(chosen)}`,
        "success",
      );
      closeMedia();
      void refreshDownloads();
      void refreshMedia();
    } catch (e) {
      toast("Could not start download", String(e), "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open={!!request}
      onClose={closeMedia}
      title="Choose download quality"
      subtitle={probe?.title || request?.title || "Inspect media stream"}
      icon={<Clapperboard size={16} />}
      width="max-w-xl"
      footer={
        <>
          <button className="btn btn-ghost" onClick={closeMedia}>
            Cancel
          </button>
          <button
            className="btn btn-primary"
            disabled={busy || !chosen || probe?.drm}
            onClick={() => void download()}
          >
            {busy ? <Loader2 size={14} className="animate-spin" /> : <Download size={14} />}
            Download
          </button>
        </>
      }
    >
      {busy && !probe && (
        <div className="flex flex-col items-center justify-center py-12">
          <Loader2 size={22} className="animate-spin accent-text" />
          <div className="mt-3 text-[12px] text-muted">Analyzing media streams…</div>
        </div>
      )}

      {error && (
        <div className="flex items-start gap-2 rounded-xl border border-rose-400/25 bg-rose-500/10 p-3 text-[12px] text-rose-200">
          <AlertTriangle size={15} className="mt-0.5 shrink-0" />
          <div>
            <div className="font-semibold">Could not analyze this media</div>
            <div className="mt-0.5 break-words text-[11px] text-rose-200/80">{error}</div>
          </div>
        </div>
      )}

      {probe && (
        <div className="space-y-3">
          <div className="flex flex-wrap items-center gap-2 text-[11px] text-muted">
            <span className="chip uppercase tracking-wide">{probe.kind}</span>
            {probe.durationSecs ? <span className="chip">{duration(probe.durationSecs)}</span> : null}
            <span className="chip">{variants.length} variant{variants.length === 1 ? "" : "s"}</span>
            {probe.note && <span className="text-subtle">{probe.note}</span>}
          </div>

          {probe.drm && (
            <div className="flex items-start gap-2 rounded-xl border border-amber-400/25 bg-amber-400/10 p-3 text-[12px] text-amber-200">
              <ShieldAlert size={15} className="mt-0.5 shrink-0" />
              <div>
                <div className="font-semibold">DRM protected stream</div>
                <div className="mt-0.5 text-[11px] text-amber-200/80">
                  FDMX does not circumvent DRM or encryption. This content cannot be downloaded.
                </div>
              </div>
            </div>
          )}

          {probe.kind === "site" && (
            <div>
              <label className="label">Save to</label>
              <div className="flex gap-1.5">
                <input
                  className="input"
                  value={directory}
                  onChange={(e) => setDirectory(e.target.value)}
                  placeholder="Default downloads folder"
                />
                <button className="btn shrink-0 px-3" onClick={() => void browse()}>
                  <FolderOpen size={13} />
                </button>
              </div>
            </div>
          )}


          <div className="space-y-1.5">
            {variants.map((v) => {
              const active = v.id === selected;
              return (
                <button
                  key={v.id}
                  disabled={probe.drm || busy}
                  onClick={() => setSelected(v.id)}
                  className={`flex w-full items-center gap-3 rounded-xl border p-3 text-left transition-all ${
                    active
                      ? "border-[rgb(var(--accent)/0.55)] bg-[rgb(var(--accent)/0.1)]"
                      : "border-[var(--border)] bg-[var(--panel)] hover:border-[var(--border-strong)]"
                  } ${probe.drm ? "opacity-60" : ""}`}
                >
                  <div
                    className={`flex h-8 w-8 items-center justify-center rounded-lg ${
                      v.audioOnly ? "bg-rose-400/10 text-rose-300" : "bg-sky-400/10 text-sky-300"
                    }`}
                  >
                    {v.audioOnly ? <Music2 size={15} /> : <Sparkles size={15} />}
                  </div>
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span className="text-[12.5px] font-semibold text-[var(--text)]">{qualityLabel(v)}</span>
                      {v.codecs && <span className="chip px-1.5 py-0 text-[9px]">{v.codecs}</span>}
                      {v.container && <span className="chip px-1.5 py-0 text-[9px] uppercase">{v.container}</span>}
                    </div>
                    <div className="mt-0.5 truncate text-[10.5px] text-subtle">
                      {v.width && v.height ? `${v.width}×${v.height}` : v.audioOnly ? "audio track" : "adaptive"}
                      {v.bandwidth ? ` · ${(v.bandwidth / 1000).toFixed(0)} kbps` : ""}
                      {` · ${v.id.slice(0, 18)}`}
                    </div>
                  </div>
                  <div
                    className={`flex h-5 w-5 shrink-0 items-center justify-center rounded-full border ${
                      active
                        ? "border-[rgb(var(--accent))] bg-[rgb(var(--accent))] text-white"
                        : "border-[var(--border-strong)]"
                    }`}
                  >
                    {active && <Check size={11} strokeWidth={3} />}
                  </div>
                </button>
              );
            })}
          </div>

          {variants.length === 0 && !error && (
            <div className="rounded-xl border border-[var(--border)] bg-[var(--panel)] p-4 text-[12px] text-muted">
              No downloadable variants were found for this URL. It may be a regular file — add it from the
              New Download dialog instead.
            </div>
          )}

          <div className="rounded-xl border border-[var(--border)] bg-[var(--panel)] p-3 text-[10.5px] leading-relaxed text-subtle">
            {probe.kind === "site"
              ? "The selected video and audio are downloaded with yt-dlp and merged into one file. Audio-only saves the best available audio track."
              : "Segments are downloaded in parallel with resume support, then combined into a single file."}
            {settings?.autoRemux ? " FFmpeg remux is enabled for compatible stream formats." : ""}
          </div>
        </div>
      )}

      {busy && probe && (
        <div className="mt-3">
          <ProgressBar value={70} total={100} />
        </div>
      )}
    </Modal>
  );
}

