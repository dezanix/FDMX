import { useMemo } from "react";
import {
  Activity,
  ArrowDownToLine,
  ArrowRight,
  CheckCheck,
  Clock3,
  Download,
  HardDrive,
  Pause,
  Play,
  Plus,
  Rocket,
  TriangleAlert,
  Zap,
} from "lucide-react";
import { useShallow } from "zustand/react/shallow";
import { useApp } from "../lib/store";
import { api } from "../lib/api";
import { bytes, speed, timeAgo } from "../lib/format";
import { DownloadList } from "../components/Downloads";
import { EmptyState, PageHeader, SpeedGraph, StatCard } from "../components/UI";

export function OverviewPage() {
  const {
    downloads,
    active,
    totalSpeed,
    speedHistory,
    info,
    setPage,
    setAddOpen,
    toast,
    refreshDownloads,
    detected,
  } = useApp(
    useShallow((s) => ({
      downloads: s.downloads,
      active: s.active,
      totalSpeed: s.totalSpeed,
      speedHistory: s.speedHistory,
      info: s.info,
      setPage: s.setPage,
      setAddOpen: s.setAddOpen,
      toast: s.toast,
      refreshDownloads: s.refreshDownloads,
      detected: s.detected,
    })),
  );

  const activeList = useMemo(
    () => downloads.filter((d) => d.status === "downloading").slice(0, 6),
    [downloads],
  );
  const queued = useMemo(() => downloads.filter((d) => d.status === "queued").slice(0, 5), [downloads]);
  const completed = useMemo(
    () =>
      downloads
        .filter((d) => d.status === "completed")
        .sort((a, b) => (b.completedAt ?? "").localeCompare(a.completedAt ?? ""))
        .slice(0, 5),
    [downloads],
  );
  const failed = downloads.filter((d) => d.status === "failed").length;
  const activeCount = activeList.length || Object.keys(active).length;
  const downloadedTotal = info?.totalDownloaded ?? 0;
  const free = info?.freeSpace ?? 0;

  const pauseAll = async () => {
    try {
      await api.pauseAll();
      toast("All downloads paused", undefined, "success");
      setTimeout(() => void refreshDownloads(), 300);
    } catch (e) {
      toast("Could not pause all", String(e), "error");
    }
  };
  const resumeAll = async () => {
    try {
      await api.resumeAll();
      toast("Queue resumed", undefined, "success");
      setTimeout(() => void refreshDownloads(), 300);
    } catch (e) {
      toast("Could not resume", String(e), "error");
    }
  };

  const empty = downloads.length === 0;

  return (
    <div className="space-y-5">
      <PageHeader
        eyebrow="Dashboard"
        title="Overview"
        description="Your transfers, queue and disk health at a glance — everything stays on this machine."
        actions={
          <>
            <button className="btn btn-ghost" onClick={() => void pauseAll()}>
              <Pause size={13} /> Pause all
            </button>
            <button className="btn" onClick={() => void resumeAll()}>
              <Play size={13} /> Resume all
            </button>
            <button className="btn btn-primary" onClick={() => setAddOpen(true)}>
              <Plus size={14} /> New download
            </button>
          </>
        }
      />

      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <StatCard
          icon={<Activity size={16} />}
          label="Active transfers"
          value={String(activeCount)}
          sub={activeCount > 0 ? speed(totalSpeed) : "idle"}
          tone="sky"
          onClick={() => setPage("downloading")}
        />
        <StatCard
          icon={<CheckCheck size={16} />}
          label="Completed files"
          value={String(info?.completedCount ?? 0)}
          sub={bytes(downloadedTotal)}
          tone="emerald"
          onClick={() => setPage("completed")}
        />
        <StatCard
          icon={<Clock3 size={16} />}
          label="Queued"
          value={String(downloads.filter((d) => d.status === "queued").length)}
          sub="waiting for a slot"
          tone="amber"
          onClick={() => setPage("queued")}
        />
        <StatCard
          icon={<TriangleAlert size={16} />}
          label="Needs attention"
          value={String(failed)}
          sub={failed > 0 ? "failed downloads" : "all healthy"}
          tone={failed > 0 ? "rose" : "accent"}
          onClick={() => setPage("failed")}
        />
      </div>

      {empty ? (
        <div className="panel fade-in">
          <EmptyState
            icon={<Rocket size={22} />}
            title="Welcome to FAHIM DOWNLOAD MANAGER"
            body="Add your first link to see live speed charts, segmented transfers and the smart download queue in action. Browser integration lets you send downloads straight from Chrome, Edge, Brave or Firefox."
            action={
              <div className="flex gap-2">
                <button className="btn btn-primary" onClick={() => setAddOpen(true)}>
                  <Plus size={14} /> Add a download
                </button>
                <button className="btn" onClick={() => setPage("settings")}>
                  Set up browser integration
                </button>
              </div>
            }
          />
          <div className="grid grid-cols-1 gap-px border-t border-[var(--border)] bg-[var(--border)] sm:grid-cols-3">
            {[
              { icon: <Zap size={15} />, title: "Segmented engine", body: "Up to 32 parallel connections with resume & retry." },
              { icon: <Download size={15} />, title: "Media aware", body: "HLS and DASH streams with quality selection." },
              { icon: <HardDrive size={15} />, title: "Local & private", body: "No cloud, no telemetry, SQLite on disk." },
            ].map((f) => (
              <div key={f.title} className="bg-[var(--panel)] px-5 py-4">
                <div className="flex h-8 w-8 items-center justify-center rounded-lg border border-[var(--border)] text-[rgb(var(--accent))]">
                  {f.icon}
                </div>
                <div className="mt-2 text-[12px] font-semibold text-[var(--text)]">{f.title}</div>
                <div className="mt-0.5 text-[10.5px] leading-relaxed text-subtle">{f.body}</div>
              </div>
            ))}
          </div>
        </div>
      ) : (
        <>
          <div className="grid grid-cols-1 gap-3 lg:grid-cols-3">
            <div className="panel p-4 lg:col-span-2">
              <div className="flex items-start justify-between">
                <div>
                  <div className="text-[11px] font-semibold uppercase tracking-[0.14em] text-subtle">
                    Throughput
                  </div>
                  <div className="mt-0.5 text-[10.5px] text-muted">Rolling 2-minute live sample</div>
                </div>
                <div className="flex items-center gap-1.5">
                  <span className="chip">
                    <Activity size={10} className="accent-text" />
                    {activeCount} active
                  </span>
                  {info && <span className="chip">{bytes(downloadedTotal)} total</span>}
                </div>
              </div>
              <div className="mt-3">
                <SpeedGraph data={speedHistory} live={activeCount > 0} />
              </div>
            </div>

            <div className="panel flex flex-col p-4">
              <div className="flex items-center justify-between">
                <div className="text-[11px] font-semibold uppercase tracking-[0.14em] text-subtle">Disk</div>
                <HardDrive size={14} className="text-subtle" />
              </div>
              <div className="mt-3 flex items-center gap-4">
                <DiskRing used={downloadedTotal} free={free} />
                <div className="min-w-0">
                  <div className="font-display text-[20px] font-semibold leading-none text-[var(--text)] tabular">
                    {bytes(free)}
                  </div>
                  <div className="mt-1 text-[10.5px] text-muted">free space</div>
                  <div className="mt-3 text-[10px] text-subtle">
                    {info?.totalFiles ?? 0} files managed
                  </div>
                </div>
              </div>
              <div className="mt-auto space-y-1.5 border-t border-[var(--border)] pt-3 text-[10.5px]">
                <Row label="Library size" value={bytes(downloadedTotal)} />
                <Row label="FFmpeg" value={info?.ffmpegAvailable ? "available" : "not installed"} tone={info?.ffmpegAvailable ? "ok" : "muted"} />
                <Row label="yt-dlp" value={info?.ytdlpAvailable ? "available" : "not installed"} tone={info?.ytdlpAvailable ? "ok" : "muted"} />
                <Row label="Engine" value={`v${info?.version ?? "1.0.0"}`} />
              </div>
            </div>
          </div>

          {detected.length > 0 && (
            <button
              className="panel panel-hover flex w-full items-center gap-3 p-3.5 text-left"
              onClick={() => setPage("video")}
            >
              <div className="flex h-9 w-9 items-center justify-center rounded-xl border border-[rgb(var(--accent)/0.25)] bg-[rgb(var(--accent)/0.12)] accent-text">
                <Download size={16} />
              </div>
              <div className="min-w-0 flex-1">
                <div className="text-[12px] font-semibold text-[var(--text)]">
                  {detected.length} media stream{detected.length === 1 ? "" : "s"} detected in your browser
                </div>
                <div className="truncate text-[10.5px] text-subtle">
                  {detected.slice(0, 2).map((m) => m.title || m.url).join(" · ")}
                </div>
              </div>
              <ArrowRight size={15} className="text-subtle" />
            </button>
          )}

          <div className="grid grid-cols-1 gap-3 lg:grid-cols-3">
            <div className="panel lg:col-span-2">
              <div className="flex items-center justify-between border-b border-[var(--border)] px-4 py-3">
                <div className="flex items-center gap-2">
                  <ArrowDownToLine size={14} className="accent-text" />
                  <span className="text-[12px] font-semibold text-[var(--text)]">Active downloads</span>
                  {activeCount > 0 && (
                    <span className="chip border-sky-400/20 bg-sky-400/10 px-1.5 py-0 text-sky-300">
                      {activeCount}
                    </span>
                  )}
                </div>
                <button className="text-[10.5px] font-medium accent-text hover:underline" onClick={() => setPage("downloading")}>
                  View all
                </button>
              </div>
              {activeList.length > 0 ? (
                <DownloadList items={activeList} />
              ) : (
                <EmptyState
                  icon={<Zap size={18} />}
                  title="No active transfers"
                  body="Queued downloads start automatically when a slot is free."
                />
              )}
            </div>

            <div className="panel">
              <div className="flex items-center justify-between border-b border-[var(--border)] px-4 py-3">
                <div className="flex items-center gap-2">
                  <Clock3 size={14} className="text-amber-300" />
                  <span className="text-[12px] font-semibold text-[var(--text)]">Up next</span>
                </div>
                <button className="text-[10.5px] font-medium accent-text hover:underline" onClick={() => setPage("queued")}>
                  Queue
                </button>
              </div>
              {queued.length === 0 ? (
                <div className="px-4 py-8 text-center text-[11px] text-subtle">Queue is empty</div>
              ) : (
                <div className="divide-y divide-[var(--border)]">
                  {queued.map((d, i) => (
                    <div key={d.id} className="flex items-center gap-2.5 px-4 py-2.5">
                      <span className="w-4 text-[10px] font-semibold text-subtle tabular">{i + 1}</span>
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-[11.5px] font-medium text-[var(--text)]">{d.filename}</div>
                        <div className="text-[9.5px] text-subtle">
                          {d.totalBytes > 0 ? bytes(d.totalBytes) : "size unknown"} · priority {d.priority}
                        </div>
                      </div>
                    </div>
                  ))}
                </div>
              )}
              <div className="border-t border-[var(--border)] px-4 py-2.5">
                <button className="flex w-full items-center justify-center gap-1.5 text-[10.5px] font-medium text-muted hover:text-[var(--text)]" onClick={() => void resumeAll()}>
                  <Play size={11} /> Start all now
                </button>
              </div>
            </div>
          </div>

          <div className="panel">
            <div className="flex items-center justify-between border-b border-[var(--border)] px-4 py-3">
              <div className="flex items-center gap-2">
                <CheckCheck size={14} className="text-emerald-300" />
                <span className="text-[12px] font-semibold text-[var(--text)]">Recently completed</span>
              </div>
              <button className="text-[10.5px] font-medium accent-text hover:underline" onClick={() => setPage("completed")}>
                View all
              </button>
            </div>
            {completed.length > 0 ? (
              <DownloadList items={completed} dense />
            ) : (
              <div className="px-4 py-8 text-center text-[11px] text-subtle">
                Finished downloads will appear here. Latest activity: {timeAgo(downloads[0]?.updatedAt)}
              </div>
            )}
          </div>
        </>
      )}
    </div>
  );
}

function Row({ label, value, tone }: { label: string; value: string; tone?: "ok" | "muted" }) {
  return (
    <div className="flex items-center justify-between">
      <span className="text-subtle">{label}</span>
      <span className={tone === "ok" ? "text-emerald-300" : "text-muted"}>{value}</span>
    </div>
  );
}

function DiskRing({ used, free }: { used: number; free: number }) {
  const total = used + free;
  const ratio = total > 0 ? Math.min(1, used / total) : 0;
  const r = 26;
  const c = 2 * Math.PI * r;
  return (
    <div className="relative h-[70px] w-[70px] shrink-0">
      <svg viewBox="0 0 64 64" className="h-full w-full -rotate-90">
        <circle cx="32" cy="32" r={r} fill="none" stroke="rgba(148,163,184,0.16)" strokeWidth="7" />
        <circle
          cx="32"
          cy="32"
          r={r}
          fill="none"
          stroke="rgb(var(--accent))"
          strokeWidth="7"
          strokeLinecap="round"
          strokeDasharray={`${c * ratio} ${c}`}
        />
      </svg>
      <div className="absolute inset-0 flex flex-col items-center justify-center">
        <span className="text-[11px] font-semibold text-[var(--text)] tabular">{(ratio * 100).toFixed(0)}%</span>
        <span className="text-[8px] uppercase tracking-wider text-subtle">used</span>
      </div>
    </div>
  );
}
