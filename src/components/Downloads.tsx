import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  AlertTriangle,
  Archive,
  ArrowDownToLine,
  CheckCircle2,
  ChevronDown,
  Clock3,
  ExternalLink,
  File,
  FileText,
  Film,
  FolderOpen,
  Image as ImageIcon,
  Link2,
  Loader2,
  Pause,
  Pencil,
  Play,
  RotateCw,
  ShieldCheck,
  Trash2,
  Music2,
  Package,
  X,
  Zap,
} from "lucide-react";
import type { Download, TorrentFile } from "../lib/types";
import { api } from "../lib/api";
import { useApp } from "../lib/store";
import {
  bytes,
  dateTime,
  eta,
  hostname,
  pct,
  speed,
  statusLabel,
  statusTone,
  timeAgo,
} from "../lib/format";
import { Modal, ProgressBar } from "./UI";

function KindIcon({ category, size = 16 }: { category: string; size?: number }) {
  const cls = "shrink-0";
  switch (category) {
    case "Videos":
      return <Film size={size} className={cls} />;
    case "Music":
      return <Music2 size={size} className={cls} />;
    case "Images":
      return <ImageIcon size={size} className={cls} />;
    case "Documents":
      return <FileText size={size} className={cls} />;
    case "Archives":
      return <Archive size={size} className={cls} />;
    case "Software":
      return <Package size={size} className={cls} />;
    default:
      return <File size={size} className={cls} />;
  }
}

function useActions() {
  const toast = useApp((s) => s.toast);
  const refreshDownloads = useApp((s) => s.refreshDownloads);
  const refreshInfo = useApp((s) => s.refreshInfo);
  const [busy, setBusy] = useState<string | null>(null);

  const run = async (label: string, fn: () => Promise<unknown>, id?: string) => {
    try {
      if (id) setBusy(id);
      await fn();
      toast(label, undefined, "success");
    } catch (e) {
      toast("Action failed", String(e), "error");
    } finally {
      setBusy(null);
      setTimeout(() => {
        void refreshDownloads();
        void refreshInfo();
      }, 250);
    }
  };

  return { run, busy, toast };
}

function ActionButtons({ d, onRename }: { d: Download; onRename: () => void }) {
  const { run, busy } = useActions();
  const active = d.status === "downloading" || d.status === "queued" || d.status === "seeding";

  return (
    <div className="flex items-center gap-0.5">
      {active && (
        <button
          className="icon-btn"
          title="Pause"
          onClick={() => void run("Download paused", () => api.pause(d.id), d.id)}
        >
          {busy === d.id ? <Loader2 size={14} className="animate-spin" /> : <Pause size={14} />}
        </button>
      )}
      {d.status === "paused" && (
        <button
          className="icon-btn"
          title="Resume"
          onClick={() => void run("Download resumed", () => api.resume(d.id), d.id)}
        >
          {busy === d.id ? <Loader2 size={14} className="animate-spin" /> : <Play size={14} />}
        </button>
      )}
      {(d.status === "failed" || d.status === "cancelled") && (
        <button
          className="icon-btn"
          title="Retry"
          onClick={() => void run("Retrying download", () => api.retry(d.id), d.id)}
        >
          {busy === d.id ? <Loader2 size={14} className="animate-spin" /> : <RotateCw size={14} />}
        </button>
      )}
      {d.status === "completed" && d.filePath && (
        <>
          <button
            className="icon-btn"
            title="Open file"
            onClick={() => void run("Opening file", () => api.openPath(d.filePath!))}
          >
            <ExternalLink size={14} />
          </button>
          <button
            className="icon-btn"
            title="Show in folder"
            onClick={() => void run("Opening folder", () => api.revealPath(d.filePath!))}
          >
            <FolderOpen size={14} />
          </button>
          {d.kind !== "torrent" && (
            <button className="icon-btn" title="Rename file" onClick={onRename}>
              <Pencil size={14} />
            </button>
          )}
        </>
      )}
      {d.status !== "completed" && d.status !== "cancelled" && (
        <button
          className="icon-btn"
          title="Cancel"
          onClick={() => void run("Download cancelled", () => api.cancel(d.id), d.id)}
        >
          <X size={14} />
        </button>
      )}
      <button
        className="icon-btn hover:!border-rose-400/30 hover:!bg-rose-500/10 hover:!text-rose-300"
        title="Delete from PC"
        onClick={() => {
          if (
            !window.confirm(
              `Permanently delete “${d.filename}” from this PC? This removes the downloaded file and cannot be undone.`,
            )
          )
            return;
          void run("Deleted from PC", () => api.remove(d.id, true), d.id);
        }}
      >
        <Trash2 size={14} />
      </button>
    </div>
  );
}

export function DownloadRow({ d, dense = false }: { d: Download; dense?: boolean }) {
  const { run } = useActions();
  const [expanded, setExpanded] = useState(false);
  const [renameOpen, setRenameOpen] = useState(false);
  const activeProgress = useApp((s) => s.active[d.id]);
  const downloaded = activeProgress?.downloaded ?? d.downloadedBytes;
  const total = activeProgress?.total ?? d.totalBytes;
  const liveSpeed = activeProgress?.speed ?? 0;
  const uploadSpeed = activeProgress?.uploadSpeed ?? 0;
  const ratio = activeProgress?.ratio ?? 0;
  const peers = activeProgress?.peers ?? 0;
  const seeders = activeProgress?.seeders ?? 0;
  const connections = activeProgress?.connections ?? d.activeConnections;
  const percent = pct(downloaded, total);
  const active = d.status === "downloading";
  const torrent = d.kind === "torrent";
  const [filesOpen, setFilesOpen] = useState(false);

  return (
    <div className="row-hover group rounded-xl border border-transparent transition-colors">
      <div
        className={`flex cursor-pointer items-center gap-3 px-3 ${dense ? "py-2" : "py-2.5"}`}
        onClick={() => setExpanded((v) => !v)}
      >
        <div
          className={`relative flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border ${
            d.status === "completed"
              ? "border-emerald-400/20 bg-emerald-400/10 text-emerald-300"
              : d.status === "seeding"
                ? "border-violet-400/20 bg-violet-400/10 text-violet-300"
                : d.status === "failed"
                  ? "border-rose-400/20 bg-rose-400/10 text-rose-300"
                  : "border-[var(--border)] bg-[var(--panel-strong)] text-muted"
          }`}
        >
          <KindIcon category={d.category} size={16} />
          {(active || d.status === "seeding") && (
            <span
              className={`absolute -bottom-0.5 -right-0.5 h-2 w-2 rounded-full border border-[var(--bg)] ${
                d.status === "seeding" ? "bg-violet-400" : "bg-emerald-400"
              }`}
            />
          )}
        </div>

        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <span className="truncate text-[12.5px] font-medium text-[var(--text)]" title={d.filename}>
              {d.filename}
            </span>
            <span className={`chip shrink-0 border px-1.5 py-0 text-[9.5px] ${statusTone(d.status)}`}>
              {statusLabel(d.status)}
            </span>
            {!d.resumable && d.status === "downloading" && (
              <span className="chip shrink-0 border-amber-400/20 bg-amber-400/10 px-1.5 py-0 text-[9px] text-amber-300">
                no resume
              </span>
            )}
            {d.checksumAlgorithm && (
              <ShieldCheck size={11} className="shrink-0 text-emerald-300/80" />
            )}
          </div>
          <div className="mt-1 flex items-center gap-2 text-[10.5px] text-subtle">
            <span className="truncate">{hostname(d.finalUrl || d.url)}</span>
            <span className="text-[var(--border-strong)]">•</span>
            <span className="tabular">{bytes(downloaded)} / {total > 0 ? bytes(total) : "unknown"}</span>
            {active && torrent && (
              <>
                <span className="text-[var(--border-strong)]">•</span>
                <span className="inline-flex items-center gap-1 text-violet-300/90">
                  <Zap size={9} /> {peers} peers · {seeders} seeders
                </span>
              </>
            )}
            {active && !torrent && connections > 0 && (
              <>
                <span className="text-[var(--border-strong)]">•</span>
                <span className="inline-flex items-center gap-1 text-sky-300/90">
                  <Zap size={9} /> {connections} conn
                </span>
              </>
            )}
            {d.status === "completed" && d.completedAt && (
              <>
                <span className="text-[var(--border-strong)]">•</span>
                <span>{timeAgo(d.completedAt)}</span>
              </>
            )}
          </div>
          {(d.status === "downloading" ||
            d.status === "seeding" ||
            d.status === "paused" ||
            d.status === "queued") && (
            <div className="mt-1.5 flex items-center gap-2">
              <ProgressBar value={downloaded} total={total} status={d.status} className="flex-1" />
              <span className="w-9 text-right text-[10px] font-semibold text-muted tabular">
                {percent.toFixed(0)}%
              </span>
            </div>
          )}
          {d.status === "failed" && d.error && (
            <div className="mt-1 flex items-center gap-1 truncate text-[10.5px] text-rose-300/80">
              <AlertTriangle size={10} className="shrink-0" />
              <span className="truncate">{d.error}</span>
            </div>
          )}
        </div>

        <div className="hidden w-[110px] shrink-0 text-right sm:block">
          {d.status === "downloading" ? (
            <>
              <div className="text-[12px] font-semibold text-[var(--text)] tabular">{speed(liveSpeed)}</div>
              <div className="text-[10px] text-subtle">
                ETA {eta(activeProgress?.eta ?? null)}
              </div>
            </>
          ) : d.status === "seeding" ? (
            <>
              <div className="text-[12px] font-semibold text-violet-300 tabular">{speed(uploadSpeed)}</div>
              <div className="text-[10px] text-subtle">ratio {ratio.toFixed(2)}</div>
            </>
          ) : d.status === "completed" ? (
            <>
              <div className="text-[12px] font-medium text-[var(--text)] tabular">{bytes(d.totalBytes)}</div>
              <div className="text-[10px] text-emerald-300/80">Completed</div>
            </>
          ) : d.status === "queued" ? (
            <>
              <div className="flex items-center justify-end gap-1 text-[11px] text-amber-300/90">
                <Clock3 size={10} /> Queued
              </div>
              <div className="text-[10px] text-subtle">priority {d.priority}</div>
            </>
          ) : (
            <div className="text-[11px] text-subtle">{statusLabel(d.status)}</div>
          )}
        </div>

        <div className="flex shrink-0 items-center gap-0.5" onClick={(e) => e.stopPropagation()}>
          <ActionButtons d={d} onRename={() => setRenameOpen(true)} />
          <button className="icon-btn" onClick={() => setExpanded((v) => !v)} title="Details">
            <ChevronDown
              size={14}
              className={`transition-transform ${expanded ? "rotate-180" : ""}`}
            />
          </button>
        </div>
      </div>

      <AnimatePresence initial={false}>
        {expanded && (
          <motion.div
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ duration: 0.2 }}
            className="overflow-hidden"
          >
            <div className="mx-3 mb-2.5 grid grid-cols-1 gap-x-6 gap-y-2 rounded-xl border border-[var(--border)] bg-[var(--panel)] px-3.5 py-3 text-[11px] sm:grid-cols-2">
              <Detail label="Source URL" value={d.finalUrl || d.url} mono icon={<Link2 size={10} />} />
              <Detail label="Save location" value={d.filePath || d.directory} mono />
              <Detail
                label="Type"
                value={`${d.kind.toUpperCase()} · ${d.category}${d.mimeType ? ` · ${d.mimeType}` : ""}`}
              />
              <Detail
                label={torrent ? "Peers" : "Segments"}
                value={
                  torrent
                    ? `${peers} connected · ${seeders} seeders · ratio ${ratio.toFixed(2)}`
                    : `${d.connections} planned · ${d.activeConnections} active`
                }
                icon={<ArrowDownToLine size={10} />}
              />
              <Detail label="Created" value={dateTime(d.createdAt)} />
              <Detail label="Started" value={dateTime(d.startedAt)} />
              <Detail
                label="Resumable"
                value={
                  torrent
                    ? "Yes — torrent piece verification"
                    : d.resumable
                      ? "Yes — byte-range support"
                      : "No — server lacks range support"
                }
                icon={d.resumable ? <CheckCircle2 size={10} className="text-emerald-300" /> : <AlertTriangle size={10} className="text-amber-300" />}
              />
              <Detail
                label="Checksum"
                value={
                  d.checksumAlgorithm
                    ? `${d.checksumAlgorithm.toUpperCase()} · ${
                        d.checksumActual
                          ? d.checksumActual === d.checksumExpected
                            ? "verified"
                            : "mismatch"
                          : "pending"
                      }`
                    : "Not set"
                }
              />
              <div className="sm:col-span-2">
                <div className="mb-1 text-[9.5px] font-semibold uppercase tracking-[0.14em] text-subtle">
                  Quick actions
                </div>
                <div className="flex flex-wrap items-center gap-1.5">
                  {d.status !== "completed" && (
                    <button
                      className="btn h-7 px-2.5 text-[10.5px]"
                      onClick={() => void api.setPriority(d.id, Math.min(10, d.priority + 1))}
                    >
                      Raise priority ({d.priority})
                    </button>
                  )}
                  {d.status === "completed" && d.filePath && (
                    <button
                      className="btn h-7 px-2.5 text-[10.5px]"
                      onClick={() => void run("Opening file", () => api.openPath(d.filePath!))}
                    >
                      <ExternalLink size={12} /> Open
                    </button>
                  )}
                  {torrent &&
                    (d.status === "downloading" ||
                      d.status === "seeding" ||
                      d.status === "paused") && (
                      <button className="btn h-7 px-2.5 text-[10.5px]" onClick={() => setFilesOpen(true)}>
                        <FileText size={12} /> Browse files
                      </button>
                    )}
                  {d.status === "completed" && d.filePath && d.kind !== "torrent" && (
                    <button
                      className="btn h-7 px-2.5 text-[10.5px]"
                      onClick={() => setRenameOpen(true)}
                    >
                      <Pencil size={12} /> Rename
                    </button>
                  )}
                  {d.status === "completed" && d.filePath && (
                    <button className="btn h-7 px-2.5 text-[10.5px]" onClick={() => void api.recheck(d.id)}>
                      <ChevronDown size={12} /> Verify integrity
                    </button>
                  )}
                  <button
                    className="btn h-7 px-2.5 text-[10.5px]"
                    onClick={() => void navigator.clipboard.writeText(d.finalUrl || d.url)}
                  >
                    Copy link
                  </button>
                  <button
                    className="btn h-7 px-2.5 text-[10.5px]"
                    onClick={() => void api.revealPath(d.filePath || d.directory)}
                  >
                    Open folder
                  </button>
                  <button
                    className="btn btn-danger h-7 px-2.5 text-[10.5px]"
                    onClick={() => {
                      if (
                        window.confirm(
                          `Permanently delete “${d.filename}” from this PC? This removes the downloaded file and cannot be undone.`,
                        )
                      ) {
                        void run("Deleted from PC", () => api.remove(d.id, true), d.id);
                      }
                    }}
                  >
                    <Trash2 size={11} /> Delete from PC
                  </button>
                </div>
              </div>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      <RenameDialog d={d} open={renameOpen} onClose={() => setRenameOpen(false)} />
      <TorrentFilesDialog d={d} open={filesOpen} onClose={() => setFilesOpen(false)} />
    </div>
  );
}

function TorrentFilesDialog({
  d,
  open,
  onClose,
}: {
  d: Download;
  open: boolean;
  onClose: () => void;
}) {
  const toast = useApp((s) => s.toast);
  const refreshDownloads = useApp((s) => s.refreshDownloads);
  const [files, setFiles] = useState<TorrentFile[]>([]);
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setBusy(true);
    setError(null);
    void api
      .torrentFiles(d.id)
      .then((items) => {
        setFiles(items);
        setSelected(new Set(items.filter((file) => file.selected).map((file) => file.index)));
      })
      .catch((e) => setError(String(e)))
      .finally(() => setBusy(false));
  }, [open, d.id]);

  const toggle = (index: number) => {
    setSelected((current) => {
      const next = new Set(current);
      if (next.has(index)) next.delete(index);
      else next.add(index);
      return next;
    });
  };

  const save = async () => {
    if (selected.size === 0 || busy) return;
    setBusy(true);
    setError(null);
    try {
      await api.setTorrentFiles(d.id, Array.from(selected));
      toast("Torrent files updated", undefined, "success");
      await refreshDownloads();
      onClose();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Torrent files"
      subtitle="Choose which files FDMX should download."
      width="max-w-lg"
      footer={
        <>
          <button className="btn btn-ghost" onClick={onClose}>
            Cancel
          </button>
          <button className="btn btn-primary" onClick={() => void save()} disabled={busy || selected.size === 0}>
            {busy && <Loader2 size={13} className="animate-spin" />} Save selection
          </button>
        </>
      }
    >
      {error && (
        <div className="mb-2 rounded-lg border border-rose-400/25 bg-rose-500/10 px-2.5 py-1.5 text-[11px] text-rose-300">
          {error}
        </div>
      )}
      {busy && files.length === 0 ? (
        <div className="flex items-center gap-2 py-6 text-[12px] text-subtle">
          <Loader2 size={14} className="animate-spin" /> Loading files...
        </div>
      ) : (
        <div className="max-h-[55vh] space-y-1 overflow-y-auto pr-1">
          {files.map((file) => (
            <label
              key={file.index}
              className="flex cursor-pointer items-center gap-2.5 rounded-lg border border-[var(--border)] bg-[var(--panel)] px-2.5 py-2"
            >
              <input
                type="checkbox"
                checked={selected.has(file.index)}
                onChange={() => toggle(file.index)}
              />
              <span className="min-w-0 flex-1 truncate text-[11.5px] text-[var(--text)]" title={file.name}>
                {file.name}
              </span>
              <span className="shrink-0 text-[10px] text-subtle tabular">{bytes(file.length)}</span>
            </label>
          ))}
        </div>
      )}
    </Modal>
  );
}

function RenameDialog({
  d,
  open,
  onClose,
}: {
  d: Download;
  open: boolean;
  onClose: () => void;
}) {
  const toast = useApp((s) => s.toast);
  const refreshDownloads = useApp((s) => s.refreshDownloads);
  const refreshInfo = useApp((s) => s.refreshInfo);
  const [name, setName] = useState(d.filename);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setName(d.filename);
    setBusy(false);
    setError(null);
  }, [open, d.id, d.filename]);

  const submit = async () => {
    const next = name.trim();
    if (!next || busy) return;
    setBusy(true);
    setError(null);
    try {
      await api.rename(d.id, next);
      toast("File renamed", undefined, "success");
      onClose();
      setTimeout(() => {
        void refreshDownloads();
        void refreshInfo();
      }, 250);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Rename downloaded file"
      subtitle={d.directory}
      icon={<Pencil size={16} />}
      width="max-w-md"
      footer={
        <>
          <button className="btn btn-ghost" onClick={onClose} disabled={busy}>
            Cancel
          </button>
          <button
            className="btn btn-primary"
            onClick={() => void submit()}
            disabled={busy || !name.trim()}
          >
            {busy ? <Loader2 size={14} className="animate-spin" /> : <Pencil size={14} />}
            Rename
          </button>
        </>
      }
    >
      <label className="label" htmlFor={`rename-${d.id}`}>
        File name
      </label>
      <input
        id={`rename-${d.id}`}
        className="input"
        value={name}
        autoFocus
        spellCheck={false}
        onChange={(e) => {
          setName(e.target.value);
          setError(null);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            void submit();
          }
        }}
      />
      <p className="mt-1.5 text-[10.5px] text-subtle">
        The file on disk is renamed too. The original extension is kept if you omit it.
      </p>
      {error && (
        <div className="mt-2 rounded-lg border border-rose-400/25 bg-rose-500/10 px-2.5 py-1.5 text-[11px] text-rose-300">
          {error}
        </div>
      )}
    </Modal>
  );
}

function Detail({
  label,
  value,
  mono,
  icon,
}: {
  label: string;
  value: string;
  mono?: boolean;
  icon?: React.ReactNode;
}) {
  return (
    <div className="min-w-0">
      <div className="mb-0.5 flex items-center gap-1 text-[9.5px] font-semibold uppercase tracking-[0.14em] text-subtle">
        {icon}
        {label}
      </div>
      <div
        className={`truncate text-[var(--text)]/85 ${mono ? "font-mono text-[10px]" : ""}`}
        title={value}
      >
        {value}
      </div>
    </div>
  );
}

export function DownloadList({ items, dense }: { items: Download[]; dense?: boolean }) {
  if (items.length === 0) return null;
  return (
    <div className="divide-y divide-[var(--border)]">
      {items.map((d) => (
        <DownloadRow key={d.id} d={d} dense={dense} />
      ))}
    </div>
  );
}

