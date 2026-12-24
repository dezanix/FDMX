import {
  ArrowDownToLine,
  CalendarClock,
  CheckCheck,
  Download,
  History as HistoryIcon,
  LayoutDashboard,
  Settings as SettingsIcon,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { useShallow } from "zustand/react/shallow";
import { BrandWordmark } from "./Brand";
import { useApp, type PageKey } from "../lib/store";
import { compactSpeed, speed } from "../lib/format";

type NavEntry = {
  key: PageKey;
  label: string;
  icon: LucideIcon;
  count?: number;
  category?: string | null;
};

function NavButton({ entry, active, onClick }: { entry: NavEntry; active: boolean; onClick: () => void }) {
  const Icon = entry.icon;
  return (
    <button
      className={`nav-item ${active ? "active" : ""}`}
      onClick={onClick}
      title={entry.label}
      aria-current={active ? "page" : undefined}
    >
      <Icon size={17} strokeWidth={1.9} className="nav-icon shrink-0" />
      <span className="sidebar-label truncate">{entry.label}</span>
      {entry.count != null && entry.count > 0 && (
        <span className="sidebar-count nav-count ml-auto rounded-full bg-[var(--surface-deep)] px-1.5 py-0.5 text-[10px] font-semibold text-subtle tabular">
          {entry.count > 999 ? "999+" : entry.count}
        </span>
      )}
    </button>
  );
}

export function Sidebar() {
  const { page, downloads, setPage, active, totalSpeed, schedule } = useApp(
    useShallow((s) => ({
      page: s.page,
      downloads: s.downloads,
      setPage: s.setPage,
      active: s.active,
      totalSpeed: s.totalSpeed,
      schedule: s.scheduler,
    })),
  );

  const count = (status: string) => downloads.filter((d) => d.status === status).length;
  const activeCount = Object.keys(active).length;
  const compact = compactSpeed(totalSpeed);

  const library: NavEntry[] = [
    { key: "overview", label: "Overview", icon: LayoutDashboard },
    { key: "all", label: "All Downloads", icon: Download, count: downloads.length },
    { key: "downloading", label: "Downloading", icon: ArrowDownToLine, count: count("downloading") },
    { key: "completed", label: "Completed", icon: CheckCheck, count: count("completed") },
  ];

  const tools: NavEntry[] = [
    { key: "scheduler", label: "Scheduler", icon: CalendarClock, count: schedule.filter((s) => s.enabled).length },
    { key: "history", label: "History", icon: HistoryIcon },
    { key: "settings", label: "Settings", icon: SettingsIcon },
  ];

  return (
    <aside className="app-sidebar relative z-20 flex w-[236px] shrink-0 flex-col border-r border-[var(--border)] bg-[var(--surface)]">
      <div className="px-5 pb-4 pt-5">
        <BrandWordmark />
      </div>

      <nav className="sidebar-nav flex-1 space-y-6 overflow-y-auto px-3 pb-4 pt-1">
        <div>
          <div className="sidebar-section-label mb-2 px-3 text-[10px] font-semibold uppercase tracking-[0.18em] text-subtle">
            Library
          </div>
          <div className="space-y-1">
            {library.map((entry) => (
              <NavButton
                key={entry.key}
                entry={entry}
                active={page === entry.key}
                onClick={() => setPage(entry.key, entry.category ?? null)}
              />
            ))}
          </div>
        </div>

        <div>
          <div className="sidebar-section-label mb-2 px-3 text-[10px] font-semibold uppercase tracking-[0.18em] text-subtle">
            Tools
          </div>
          <div className="space-y-1">
            {tools.map((entry) => (
              <NavButton
                key={entry.key}
                entry={entry}
                active={page === entry.key}
                onClick={() => setPage(entry.key, entry.category ?? null)}
              />
            ))}
          </div>
        </div>
      </nav>

      <div className="border-t border-[var(--border)] px-4 pb-4 pt-3">
        <div className="sidebar-footer-extra rounded-2xl border border-[var(--border)] bg-[var(--surface-elevated)] p-3 shadow-[var(--shadow-soft)]">
          <div className="flex items-start justify-between">
            <div>
              <div className="text-[9.5px] font-semibold uppercase tracking-[0.14em] text-subtle">
                Total speed
              </div>
              <div className="mt-1 flex items-baseline gap-1">
                <span className="font-display text-[20px] font-semibold leading-none text-[var(--text)] tabular">
                  {compact.value}
                </span>
                <span className="text-[10px] font-medium text-subtle">{compact.unit}</span>
              </div>
            </div>
            <div className="rounded-xl bg-[var(--primary-soft)] px-2 py-1 text-center">
              <div className="text-[9px] font-semibold uppercase tracking-[0.1em] text-subtle">Active</div>
              <div className="text-[13px] font-semibold text-[var(--text)] tabular">{activeCount}</div>
            </div>
          </div>
          <div className="progress-track mt-3 h-2 w-full">
            <div
              className="progress-fill"
              style={{ width: `${Math.min(100, (totalSpeed / (12 * 1024 * 1024)) * 100)}%` }}
            />
          </div>
          <div className="mt-2 truncate text-[9.5px] text-subtle" title={activeCount > 0 ? speed(totalSpeed) : "Idle"}>
            {activeCount > 0 ? `${speed(totalSpeed)} · ${activeCount} transfer${activeCount > 1 ? "s" : ""}` : "Idle · no active transfers"}
          </div>
        </div>
        <div className="sidebar-footer-brand mt-3 flex items-center justify-between px-1">
          <span className="text-[9px] font-semibold uppercase tracking-[0.14em] text-subtle">Developed by</span>
          <span className="font-display text-[11px] font-semibold tracking-[0.12em] accent-text">MH FAHIM</span>
        </div>
      </div>
    </aside>
  );
}
