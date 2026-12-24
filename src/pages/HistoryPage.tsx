import { useMemo, useState } from "react";
import {
  CheckCircle2,
  Download,
  History as HistoryIcon,
  Pause,
  Play,
  Plus,
  RotateCcw,
  ShieldCheck,
  Trash2,
  Upload,
  XCircle,
  XOctagon,
} from "lucide-react";
import { useShallow } from "zustand/react/shallow";
import { api } from "../lib/api";
import { useApp } from "../lib/store";
import { dateTime } from "../lib/format";
import { EmptyState, PageHeader } from "../components/UI";

const EVENT_META: Record<string, { label: string; icon: React.ReactNode; tone: string }> = {
  added: { label: "Added", icon: <Plus size={12} />, tone: "text-info bg-info-soft border-info-border" },
  started: { label: "Started", icon: <Download size={12} />, tone: "text-info bg-info-soft border-info-border" },
  seeding: { label: "Seeding", icon: <Upload size={12} />, tone: "text-primary-strong bg-primary-soft border-primary-border" },
  completed: { label: "Completed", icon: <CheckCircle2 size={12} />, tone: "text-success bg-success-soft border-success-border" },
  paused: { label: "Paused", icon: <Pause size={12} />, tone: "text-warning bg-warning-soft border-warning-border" },
  resumed: { label: "Resumed", icon: <Play size={12} />, tone: "text-info bg-info-soft border-info-border" },
  cancelled: { label: "Cancelled", icon: <XCircle size={12} />, tone: "text-muted bg-[var(--surface-deep)] border-[var(--border)]" },
  removed: { label: "Removed", icon: <Trash2 size={12} />, tone: "text-muted bg-[var(--surface-deep)] border-[var(--border)]" },
  failed: { label: "Failed", icon: <XOctagon size={12} />, tone: "text-danger bg-danger-soft border-danger-border" },
  "integrity-check": {
    label: "Checksum",
    icon: <ShieldCheck size={12} />,
    tone: "text-primary-strong bg-primary-soft border-primary-border",
  },
};

function dayKey(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "Unknown";
  const today = new Date();
  const yesterday = new Date();
  yesterday.setDate(today.getDate() - 1);
  const same = (a: Date, b: Date) =>
    a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
  if (same(d, today)) return "Today";
  if (same(d, yesterday)) return "Yesterday";
  return d.toLocaleDateString(undefined, { weekday: "short", month: "short", day: "numeric", year: "numeric" });
}

export function HistoryPage() {
  const { history, downloads, refreshHistory, toast } = useApp(
    useShallow((s) => ({
      history: s.history,
      downloads: s.downloads,
      refreshHistory: s.refreshHistory,
      toast: s.toast,
    })),
  );
  const [filter, setFilter] = useState<string>("all");
  const [search, setSearch] = useState("");

  const nameById = useMemo(() => {
    const map = new Map<string, string>();
    for (const d of downloads) map.set(d.id, d.filename);
    return map;
  }, [downloads]);

  const events = useMemo(() => {
    let list = history;
    if (filter !== "all") list = list.filter((e) => e.event === filter);
    if (search.trim()) {
      const q = search.toLowerCase();
      list = list.filter(
        (e) =>
          e.event.includes(q) ||
          (e.detail ?? "").toLowerCase().includes(q) ||
          (e.downloadId ? (nameById.get(e.downloadId) ?? "").toLowerCase().includes(q) : false),
      );
    }
    return list;
  }, [history, filter, search, nameById]);

  const grouped = useMemo(() => {
    const map = new Map<string, typeof events>();
    for (const e of events) {
      const key = dayKey(e.at);
      const arr = map.get(key) ?? [];
      arr.push(e);
      map.set(key, arr);
    }
    return Array.from(map.entries());
  }, [events]);

  const availableFilters = useMemo(() => {
    const counts = new Map<string, number>();
    for (const e of history) counts.set(e.event, (counts.get(e.event) ?? 0) + 1);
    return Array.from(counts.entries()).sort((a, b) => b[1] - a[1]);
  }, [history]);

  const clear = async () => {
    if (!window.confirm("Clear the entire download history? This does not delete any files.")) return;
    try {
      await api.clearHistory();
      toast("History cleared", undefined, "success");
      await refreshHistory();
    } catch (e) {
      toast("Could not clear history", String(e), "error");
    }
  };

  return (
    <div className="space-y-4">
      <PageHeader
        eyebrow="Activity"
        title="History"
        description="A local audit trail of every download action — nothing leaves this machine."
        actions={
          <>
            <button className="btn" onClick={() => void refreshHistory()}>
              <RotateCcw size={13} /> Refresh
            </button>
            <button className="btn btn-danger" onClick={() => void clear()} disabled={history.length === 0}>
              <Trash2 size={13} /> Clear history
            </button>
          </>
        }
      />

      <div className="flex flex-wrap items-center gap-2">
        <button
          className={`chip ${filter === "all" ? "border-primary-border bg-primary-soft text-[var(--text)] shadow-[var(--shadow-inset)]" : ""}`}
          onClick={() => setFilter("all")}
        >
          <HistoryIcon size={10} /> All events
          <span className="text-subtle">{history.length}</span>
        </button>
        {availableFilters.map(([event, count]) => (
          <button
            key={event}
            className={`chip ${filter === event ? "border-primary-border bg-primary-soft text-[var(--text)] shadow-[var(--shadow-inset)]" : ""}`}
            onClick={() => setFilter(event)}
          >
            {EVENT_META[event]?.label ?? event}
            <span className="text-subtle">{count}</span>
          </button>
        ))}
        <div className="relative ml-auto w-[230px]">
          <input
            className="input h-8 py-0 text-[11.5px]"
            placeholder="Search history…"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
        </div>
      </div>

      <div className="panel overflow-hidden">
        {grouped.length === 0 ? (
          <EmptyState
            icon={<HistoryIcon size={20} />}
            title={history.length === 0 ? "No activity recorded yet" : "No matching events"}
            body={
              history.length === 0
                ? "Actions like adding, pausing, completing and removing downloads are logged here automatically."
                : "Try another filter or search term."
            }
          />
        ) : (
          <div>
            {grouped.map(([day, items]) => (
              <div key={day}>
                <div className="sticky top-0 z-10 flex items-center gap-2 border-b border-[var(--border)] bg-[var(--surface)] px-4 py-2">
                  <span className="text-[10px] font-semibold uppercase tracking-[0.16em] text-subtle">{day}</span>
                  <span className="text-[9px] text-subtle">{items.length} events</span>
                </div>
                <div className="divide-y divide-[var(--border)]">
                  {items.map((e) => {
                    const meta = EVENT_META[e.event] ?? {
                      label: e.event,
                      icon: <HistoryIcon size={12} />,
                      tone: "text-muted bg-[var(--surface-deep)] border-[var(--border)]",
                    };
                    return (
                      <div key={e.id} className="flex items-center gap-3 px-4 py-2.5 transition-colors hover:bg-[var(--surface-deep)]">
                        <span
                          className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border ${meta.tone}`}
                        >
                          {meta.icon}
                        </span>
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-2">
                            <span className="text-[11.5px] font-medium text-[var(--text)]">{meta.label}</span>
                            {e.downloadId && (
                              <span className="truncate text-[11px] text-muted">
                                {nameById.get(e.downloadId) ?? e.downloadId.slice(0, 8)}
                              </span>
                            )}
                          </div>
                          {e.detail && (
                            <div className="truncate text-[10px] text-subtle" title={e.detail}>
                              {e.detail}
                            </div>
                          )}
                        </div>
                        <span className="shrink-0 text-[10px] text-subtle tabular">{dateTime(e.at)}</span>
                      </div>
                    );
                  })}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
