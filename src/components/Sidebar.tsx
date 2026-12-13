import {
  Archive,
  CalendarClock,
  CheckCheck,
  Clock3,
  Download,
  FileText,
  Film,
  Folder,
  History as HistoryIcon,
  Image as ImageIcon,
  Info,
  LayoutDashboard,
  Music2,
  Package,
  Pause,
  Settings as SettingsIcon,
  TriangleAlert,
  ArrowDownToLine,
  Upload,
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
    <button className={`nav-item ${active ? "active" : ""}`} onClick={onClick}>
      <Icon size={16} strokeWidth={1.9} className="nav-icon shrink-0" />
      <span className="truncate">{entry.label}</span>
      {entry.count != null && entry.count > 0 && (
        <span
          className={`ml-auto rounded-md px-1.5 py-0.5 text-[10px] font-semibold tabular ${
            active ? "bg-[rgb(var(--accent)/0.22)] text-[var(--text)]" : "bg-white/5 text-subtle"
          }`}
        >
          {entry.count > 999 ? "999+" : entry.count}
        </span>
      )}
    </button>
  );
}

export function Sidebar() {
  const { page, selectedCategory, downloads, setPage, categories, active, totalSpeed, schedule } =
    useApp(useShallow((s) => ({
      page: s.page,
      selectedCategory: s.selectedCategory,
      downloads: s.downloads,
      setPage: s.setPage,
      categories: s.categories,
      active: s.active,
      totalSpeed: s.totalSpeed,
      schedule: s.scheduler,
    })));

  const count = (status: string) => downloads.filter((d) => d.status === status).length;
  const catCount = (name: string) => downloads.filter((d) => d.category === name).length;
  const activeCount = Object.keys(active).length;
  const compact = compactSpeed(totalSpeed);

  const library: NavEntry[] = [
    { key: "overview", label: "Overview", icon: LayoutDashboard },
    { key: "all", label: "All Downloads", icon: Download, count: downloads.length },
    { key: "downloading", label: "Downloading", icon: ArrowDownToLine, count: count("downloading") },
    { key: "seeding", label: "Seeding", icon: Upload, count: count("seeding") },
    { key: "completed", label: "Completed", icon: CheckCheck, count: count("completed") },
    { key: "queued", label: "Queued", icon: Clock3, count: count("queued") },
    { key: "paused", label: "Paused", icon: Pause, count: count("paused") },
    { key: "failed", label: "Failed", icon: TriangleAlert, count: count("failed") },
  ];

  const media: NavEntry[] = [
    { key: "video", label: "Video Downloads", icon: Film, count: catCount("Videos"), category: "Videos" },
    { key: "audio", label: "Audio Downloads", icon: Music2, count: catCount("Music"), category: "Music" },
    { key: "images", label: "Images", icon: ImageIcon, count: catCount("Images"), category: "Images" },
    { key: "documents", label: "Documents", icon: FileText, count: catCount("Documents"), category: "Documents" },
    { key: "archives", label: "Archives", icon: Archive, count: catCount("Archives"), category: "Archives" },
    { key: "software", label: "Software", icon: Package, count: catCount("Software"), category: "Software" },
  ];

  const custom = categories.filter(
    (c) => !["Videos", "Music", "Images", "Documents", "Archives", "Software", "Other"].includes(c.name),
  );

  const tools: NavEntry[] = [
    { key: "scheduler", label: "Scheduler", icon: CalendarClock, count: schedule.filter((s) => s.enabled).length },
    { key: "history", label: "History", icon: HistoryIcon },
    { key: "settings", label: "Settings", icon: SettingsIcon },
    { key: "about", label: "About", icon: Info },
  ];

  return (
    <aside className="relative z-20 flex w-[228px] shrink-0 flex-col border-r border-[var(--border)] bg-[var(--bg)]/40 backdrop-blur-2xl">
      <div className="px-4 pb-3 pt-4">
        <BrandWordmark />
      </div>

      <nav className="flex-1 space-y-5 overflow-y-auto px-2.5 pb-4 pt-1">
        <div>
          <div className="mb-1.5 px-2.5 text-[10px] font-semibold uppercase tracking-[0.18em] text-subtle">
            Library
          </div>
          <div className="space-y-0.5">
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
          <div className="mb-1.5 px-2.5 text-[10px] font-semibold uppercase tracking-[0.18em] text-subtle">
            Categories
          </div>
          <div className="space-y-0.5">
            {media.map((entry) => (
              <NavButton
                key={entry.key}
                entry={entry}
                active={page === entry.key}
                onClick={() => setPage(entry.key, entry.category ?? null)}
              />
            ))}
            {custom.map((cat) => (
              <button
                key={cat.id}
                className={`nav-item ${page === "all" && selectedCategory === cat.name ? "active" : ""}`}
                onClick={() => setPage("all", cat.name)}
              >
                <Folder size={16} strokeWidth={1.9} className="nav-icon shrink-0" />
                <span className="truncate">{cat.name}</span>
                {catCount(cat.name) > 0 && (
                  <span className="ml-auto rounded-md bg-white/5 px-1.5 py-0.5 text-[10px] font-semibold text-subtle tabular">
                    {catCount(cat.name)}
                  </span>
                )}
              </button>
            ))}
          </div>
        </div>

        <div>
          <div className="mb-1.5 px-2.5 text-[10px] font-semibold uppercase tracking-[0.18em] text-subtle">
            System
          </div>
          <div className="space-y-0.5">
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

      <div className="border-t border-[var(--border)] px-3.5 pb-3 pt-3">
        <div className="flex items-end justify-between">
          <div>
            <div className="text-[10px] font-medium uppercase tracking-[0.14em] text-subtle">
              Total speed
            </div>
            <div className="mt-0.5 flex items-baseline gap-1">
              <span className="font-display text-[19px] font-semibold leading-none text-[var(--text)] tabular">
                {compact.value}
              </span>
              <span className="text-[10px] font-medium text-subtle">{compact.unit}</span>
            </div>
          </div>
          <div className="text-right">
            <div className="text-[10px] uppercase tracking-[0.14em] text-subtle">Active</div>
            <div className="text-[13px] font-semibold text-[var(--text)] tabular">{activeCount}</div>
          </div>
        </div>
        <div className="mt-2 h-1 overflow-hidden rounded-full bg-white/[0.06]">
          <div
            className="h-full rounded-full bg-[rgb(var(--accent))] transition-all duration-500"
            style={{ width: `${Math.min(100, (totalSpeed / (12 * 1024 * 1024)) * 100)}%` }}
          />
        </div>
        <div className="mt-3 flex items-center justify-between rounded-lg border border-[var(--border)] bg-[var(--panel)] px-2 py-1.5">
          <span className="text-[9.5px] font-semibold uppercase tracking-[0.16em] text-subtle">
            Developed by
          </span>
          <span className="font-display text-[11px] font-semibold tracking-[0.14em] accent-text">FAHIM</span>
        </div>
        <div className="mt-1.5 text-center text-[9px] text-subtle">
          {activeCount > 0 ? `${speed(totalSpeed)} · ${activeCount} transfer${activeCount > 1 ? "s" : ""}` : "Idle · no active transfers"}
        </div>
      </div>
    </aside>
  );
}


