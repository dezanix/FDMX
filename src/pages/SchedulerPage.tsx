import { useMemo, useState } from "react";
import {
  CalendarClock,
  CalendarPlus,
  Clock3,
  Gauge,
  Moon,
  Pause,
  Pencil,
  Play,
  Plus,
  Sun,
  Trash2,
  Zap,
} from "lucide-react";
import { useShallow } from "zustand/react/shallow";
import { api } from "../lib/api";
import { useApp } from "../lib/store";
import { dateTime, parseSpeedInput } from "../lib/format";
import type { SchedulerKind, SchedulerTask } from "../lib/types";
import { EmptyState, Modal, PageHeader, Toggle } from "../components/UI";

const KIND_META: Record<SchedulerKind, { label: string; icon: React.ReactNode; hint: string }> = {
  startAt: {
    label: "Start at a specific time",
    icon: <Play size={14} />,
    hint: "Resume the queue once at the chosen date and time.",
  },
  pauseAt: {
    label: "Pause at a specific time",
    icon: <Pause size={14} />,
    hint: "Pause every active download at the chosen date and time.",
  },
  dailyWindow: {
    label: "Daily active window",
    icon: <CalendarClock size={14} />,
    hint: "Downloads run only between these hours each day.",
  },
  speedWindow: {
    label: "Speed limit window",
    icon: <Gauge size={14} />,
    hint: "Apply a speed cap during the selected hours, then lift it automatically.",
  },
};

function nowLocal(): string {
  const d = new Date();
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function todayAt(hour: number): string {
  const d = new Date();
  d.setHours(hour, 0, 0, 0);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(hour)}:00`;
}

function describe(task: SchedulerTask): string {
  switch (task.kind) {
    case "startAt":
      return `Starts all downloads ${task.at ? `on ${dateTime(task.at)}` : "at the chosen time"}`;
    case "pauseAt":
      return `Pauses all downloads ${task.at ? `on ${dateTime(task.at)}` : "at the chosen time"}`;
    case "dailyWindow":
      return `Active every day ${task.startTime ?? "?"} – ${task.endTime ?? "?"}`;
    case "speedWindow":
      return `Speed capped to ${task.speedLimit ? `${(task.speedLimit / 1024 / 1024).toFixed(1)} MB/s` : "a limit"} from ${task.startTime ?? "?"} to ${task.endTime ?? "?"}`;
    default:
      return "Schedule";
  }
}

export function SchedulerPage() {
  const { scheduler, refreshScheduler, toast } = useApp(
    useShallow((s) => ({ scheduler: s.scheduler, refreshScheduler: s.refreshScheduler, toast: s.toast })),
  );
  const [editing, setEditing] = useState<SchedulerTask | null>(null);
  const [open, setOpen] = useState(false);

  const [name, setName] = useState("");
  const [kind, setKind] = useState<SchedulerKind>("dailyWindow");
  const [enabled, setEnabled] = useState(true);
  const [at, setAt] = useState(nowLocal());
  const [startTime, setStartTime] = useState("01:00");
  const [endTime, setEndTime] = useState("06:00");
  const [speedLimit, setSpeedLimit] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const enabledCount = useMemo(() => scheduler.filter((t) => t.enabled).length, [scheduler]);

  const reset = (task?: SchedulerTask) => {
    if (task) {
      setName(task.name);
      setKind(task.kind);
      setEnabled(task.enabled);
      setAt(task.at ?? nowLocal());
      setStartTime(task.startTime ?? "01:00");
      setEndTime(task.endTime ?? "06:00");
      setSpeedLimit(task.speedLimit ? `${(task.speedLimit / 1024 / 1024).toFixed(1)} MB/s` : "");
    } else {
      setName("");
      setKind("dailyWindow");
      setEnabled(true);
      setAt(nowLocal());
      setStartTime("01:00");
      setEndTime("06:00");
      setSpeedLimit("");
    }
    setError(null);
    setEditing(task ?? null);
    setOpen(true);
  };

  const save = async () => {
    if (!name.trim()) {
      setError("Give the schedule a name.");
      return;
    }
    if ((kind === "speedWindow") && !parseSpeedInput(speedLimit)) {
      setError("Enter a speed limit for the speed window, e.g. 5 MB/s.");
      return;
    }
    setSaving(true);
    setError(null);
    try {
      const task: SchedulerTask = {
        id: editing?.id ?? crypto.randomUUID(),
        name: name.trim(),
        kind,
        enabled,
        at: kind === "startAt" || kind === "pauseAt" ? at : null,
        startTime: kind === "dailyWindow" || kind === "speedWindow" ? startTime : null,
        endTime: kind === "dailyWindow" || kind === "speedWindow" ? endTime : null,
        speedLimit: kind === "speedWindow" ? parseSpeedInput(speedLimit) : null,
        nextRun: editing?.nextRun ?? null,
        lastRun: editing?.lastRun ?? null,
        payload: editing?.payload ?? {},
        createdAt: editing?.createdAt ?? new Date().toISOString(),
      };
      await api.saveScheduler(task);
      toast(editing ? "Schedule updated" : "Schedule created", task.name, "success");
      setOpen(false);
      await refreshScheduler();
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const toggle = async (task: SchedulerTask) => {
    try {
      await api.saveScheduler({ ...task, enabled: !task.enabled });
      await refreshScheduler();
    } catch (e) {
      toast("Could not update schedule", String(e), "error");
    }
  };

  const remove = async (task: SchedulerTask) => {
    if (!window.confirm(`Delete schedule “${task.name}”?`)) return;
    try {
      await api.deleteScheduler(task.id);
      toast("Schedule deleted", undefined, "success");
      await refreshScheduler();
    } catch (e) {
      toast("Could not delete", String(e), "error");
    }
  };

  const preset = (kind: SchedulerKind, start: string, end: string, label: string) => {
    reset();
    setKind(kind);
    setName(label);
    setStartTime(start);
    setEndTime(end);
  };

  return (
    <div className="space-y-4">
      <PageHeader
        eyebrow="Automation"
        title="Scheduler"
        description="Run downloads on your terms: overnight windows, one-off timers and quiet-hour speed caps."
        actions={
          <button className="btn btn-primary" onClick={() => reset()}>
            <Plus size={14} /> New schedule
          </button>
        }
      />

      <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
        <PresetCard
          icon={<Moon size={16} />}
          title="Overnight window"
          body="Start at 01:00 and pause at 06:00 every day."
          tone="sky"
          onClick={() => preset("dailyWindow", "01:00", "06:00", "Overnight downloads")}
        />
        <PresetCard
          icon={<Sun size={16} />}
          title="Work-hours cap"
          body="Limit speed to 2 MB/s from 09:00 to 17:00."
          tone="amber"
          onClick={() => {
            reset();
            setKind("speedWindow");
            setName("Work-hours speed cap");
            setStartTime("09:00");
            setEndTime("17:00");
            setSpeedLimit("2 MB/s");
          }}
        />
        <PresetCard
          icon={<Zap size={16} />}
          title="Unleash at night"
          body="Start the queue today at 23:00 with full speed."
          tone="emerald"
          onClick={() => {
            reset();
            setKind("startAt");
            setName("Night start");
            setAt(todayAt(23));
          }}
        />
      </div>

      <div className="panel overflow-hidden">
        <div className="flex items-center justify-between border-b border-[var(--border)] px-4 py-3">
          <div className="flex items-center gap-2">
            <CalendarClock size={14} className="accent-text" />
            <span className="text-[12px] font-semibold text-[var(--text)]">Schedules</span>
            <span className="chip px-1.5 py-0 text-[9.5px]">{scheduler.length}</span>
          </div>
          <span className="text-[10.5px] text-subtle">{enabledCount} enabled</span>
        </div>

        {scheduler.length === 0 ? (
          <EmptyState
            icon={<CalendarPlus size={20} />}
            title="No schedules yet"
            body="Create an overnight window so large transfers happen while you sleep, or cap bandwidth during meetings."
            action={
              <button className="btn btn-primary" onClick={() => reset()}>
                <Plus size={14} /> Create schedule
              </button>
            }
          />
        ) : (
          <div className="divide-y divide-[var(--border)]">
            {scheduler.map((task) => {
              const meta = KIND_META[task.kind];
              return (
                <div key={task.id} className="flex items-center gap-3 px-4 py-3 transition-colors hover:bg-[var(--surface-deep)]">
                  <div
                    className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border ${
                      task.enabled
                        ? "border-primary-border bg-primary-soft text-primary-strong"
                        : "border-[var(--border)] bg-[var(--surface-deep)] text-subtle"
                    }`}
                  >
                    {meta.icon}
                  </div>
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span className="truncate text-[12.5px] font-semibold text-[var(--text)]">{task.name}</span>
                      <span className="chip px-1.5 py-0 text-[9px]">{meta.label}</span>
                    </div>
                    <div className="mt-0.5 truncate text-[10.5px] text-subtle">{describe(task)}</div>
                    <div className="mt-0.5 flex items-center gap-2 text-[9.5px] text-subtle">
                      {task.lastRun && <span>Last run {dateTime(task.lastRun)}</span>}
                      {task.nextRun && <span>Next {dateTime(task.nextRun)}</span>}
                      {!task.lastRun && !task.nextRun && <span>Waiting for evaluation</span>}
                    </div>
                  </div>
                  <div className="flex items-center gap-1.5">
                    <Toggle checked={task.enabled} onChange={() => void toggle(task)} />
                    <button className="icon-btn" onClick={() => reset(task)} title="Edit">
                      <Pencil size={13} />
                    </button>
                    <button
                      className="icon-btn danger-hover"
                      onClick={() => void remove(task)}
                      title="Delete"
                    >
                      <Trash2 size={13} />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      <div className="flex items-start gap-2 rounded-2xl border border-[var(--border)] bg-[var(--surface-deep)] px-3.5 py-3 text-[10.5px] leading-relaxed text-muted shadow-[var(--shadow-inset)]">
        <Clock3 size={13} className="mt-0.5 shrink-0" />
        <span>
          Schedules are evaluated by the local engine every few seconds. Times use your system clock and
          are stored locally in SQLite — no online service is involved.
        </span>
      </div>

      <Modal
        open={open}
        onClose={() => setOpen(false)}
        title={editing ? "Edit schedule" : "New schedule"}
        subtitle="Automations run locally while FDMX is in the tray."
        icon={<CalendarClock size={16} />}
        width="max-w-lg"
        footer={
          <>
            <button className="btn btn-ghost" onClick={() => setOpen(false)}>
              Cancel
            </button>
            <button className="btn btn-primary" onClick={() => void save()} disabled={saving}>
              {editing ? "Save changes" : "Create schedule"}
            </button>
          </>
        }
      >
        <div className="space-y-4">
          <div>
            <label className="label">Schedule name</label>
            <input
              className="input"
              placeholder="e.g. Overnight downloads"
              value={name}
              onChange={(e) => setName(e.target.value)}
              autoFocus
            />
          </div>

          <div>
            <label className="label">Action</label>
            <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
              {(Object.keys(KIND_META) as SchedulerKind[]).map((k) => (
                <button
                  key={k}
                  onClick={() => setKind(k)}
                  className={`flex items-start gap-2 rounded-xl border p-2.5 text-left transition-colors ${
                    kind === k
                      ? "border-primary-border bg-primary-soft shadow-[var(--shadow-inset)]"
                      : "border-[var(--border)] bg-[var(--surface-deep)] hover:border-[var(--border-strong)]"
                  }`}
                >
                  <span className={`mt-0.5 ${kind === k ? "accent-text" : "text-subtle"}`}>{KIND_META[k].icon}</span>
                  <span>
                    <span className="block text-[11.5px] font-medium text-[var(--text)]">{KIND_META[k].label}</span>
                    <span className="mt-0.5 block text-[9.5px] leading-snug text-subtle">{KIND_META[k].hint}</span>
                  </span>
                </button>
              ))}
            </div>
          </div>

          {(kind === "startAt" || kind === "pauseAt") && (
            <div>
              <label className="label">Date &amp; time</label>
              <input type="datetime-local" className="input" value={at} onChange={(e) => setAt(e.target.value)} />
            </div>
          )}

          {(kind === "dailyWindow" || kind === "speedWindow") && (
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="label">From</label>
                <input type="time" className="input" value={startTime} onChange={(e) => setStartTime(e.target.value)} />
              </div>
              <div>
                <label className="label">Until</label>
                <input type="time" className="input" value={endTime} onChange={(e) => setEndTime(e.target.value)} />
              </div>
            </div>
          )}

          {kind === "speedWindow" && (
            <div>
              <label className="label">Speed limit</label>
              <input
                className="input"
                placeholder="e.g. 2 MB/s"
                value={speedLimit}
                onChange={(e) => setSpeedLimit(e.target.value)}
              />
            </div>
          )}

          <label className="flex cursor-pointer items-center justify-between rounded-2xl border border-[var(--border)] bg-[var(--surface-deep)] px-3.5 py-3 shadow-[var(--shadow-inset)]">
            <div>
              <div className="text-[12px] font-medium text-[var(--text)]">Enabled</div>
              <div className="text-[10px] text-subtle">Disabled schedules stay saved but do nothing.</div>
            </div>
            <Toggle checked={enabled} onChange={setEnabled} />
          </label>

          {error && (
            <div className="rounded-lg border border-danger-border bg-danger-soft px-2.5 py-1.5 text-[11px] text-danger">
              {error}
            </div>
          )}
        </div>
      </Modal>
    </div>
  );
}

function PresetCard({
  icon,
  title,
  body,
  tone,
  onClick,
}: {
  icon: React.ReactNode;
  title: string;
  body: string;
  tone: "sky" | "amber" | "emerald";
  onClick: () => void;
}) {
  const tones = {
    sky: "text-info bg-info-soft border-info-border",
    amber: "text-warning bg-warning-soft border-warning-border",
    emerald: "text-success bg-success-soft border-success-border",
  };
  return (
    <button className="panel panel-hover flex items-start gap-3 p-3.5 text-left" onClick={onClick}>
      <div className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border ${tones[tone]}`}>
        {icon}
      </div>
      <div>
        <div className="text-[12px] font-semibold text-[var(--text)]">{title}</div>
        <div className="mt-0.5 text-[10.5px] leading-snug text-subtle">{body}</div>
      </div>
    </button>
  );
}
