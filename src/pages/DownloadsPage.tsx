import { useMemo, useState } from "react";
import {
  Archive,
  ArrowDownToLine,
  CheckCheck,
  Clock3,
  Download as DownloadIcon,
  FileText,
  Film,
  Folder,
  Image as ImageIcon,
  Music2,
  Package,
  Pause,
  Play,
  Plus,
  Search,
  TriangleAlert,
  X,
} from "lucide-react";
import { useShallow } from "zustand/react/shallow";
import type { Download, DownloadStatus } from "../lib/types";
import { useApp } from "../lib/store";
import { api } from "../lib/api";
import { bytes, statusLabel, statusTone } from "../lib/format";
import { DownloadList } from "../components/Downloads";
import { EmptyState, PageHeader, Segmented } from "../components/UI";

type StatusFilter = "all" | DownloadStatus;

const STATUS_PAGES: Record<string, { status?: DownloadStatus; title: string; description: string }> = {
  all: { title: "All Downloads", description: "Every transfer FDMX knows about, with live progress and full control." },
  downloading: {
    status: "downloading",
    title: "Downloading",
    description: "Live transfers with segmented connections and adaptive speed.",
  },
  seeding: {
    status: "seeding",
    title: "Seeding",
    description: "Torrents sharing uploaded pieces until the ratio target is reached.",
  },
  completed: {
    status: "completed",
    title: "Completed",
    description: "Finished files verified and ready to open.",
  },
  queued: {
    status: "queued",
    title: "Queued",
    description: "Waiting for a free slot. Higher priority items start first.",
  },
  paused: {
    status: "paused",
    title: "Paused",
    description: "Suspended transfers keep their partial data and resume instantly.",
  },
  failed: {
    status: "failed",
    title: "Failed",
    description: "Retry failed transfers with exponential backoff automatically.",
  },
};

const CATEGORY_META: Record<string, { title: string; description: string; icon: React.ReactNode }> = {
  Videos: {
    title: "Video Downloads",
    description: "Movies, clips and streams — including HLS and DASH with quality selection.",
    icon: <Film size={16} />,
  },
  Music: {
    title: "Audio Downloads",
    description: "Music, podcasts and audio tracks, organized automatically.",
    icon: <Music2 size={16} />,
  },
  Images: {
    title: "Images",
    description: "Photos, wallpapers and artwork saved in their original quality.",
    icon: <ImageIcon size={16} />,
  },
  Documents: {
    title: "Documents",
    description: "PDFs, ebooks, office files and everything text-based.",
    icon: <FileText size={16} />,
  },
  Archives: {
    title: "Archives",
    description: "ZIP, RAR, 7z and compressed bundles ready to extract.",
    icon: <Archive size={16} />,
  },
  Software: {
    title: "Software",
    description: "Installers, updates and tools delivered without a browser.",
    icon: <Package size={16} />,
  },
};

export function DownloadsPage({ page }: { page: string }) {
  const { downloads, selectedCategory, setAddOpen, refreshDownloads, toast } = useApp(
    useShallow((s) => ({
      downloads: s.downloads,
      selectedCategory: s.selectedCategory,
      setAddOpen: s.setAddOpen,
      refreshDownloads: s.refreshDownloads,
      toast: s.toast,
    })),
  );

  const statusConfig = STATUS_PAGES[page];
  const category = statusConfig ? null : selectedCategory;
  const meta = category ? CATEGORY_META[category] : null;
  const title = meta?.title ?? statusConfig?.title ?? (category ? `${category}` : "Downloads");
  const description =
    meta?.description ?? statusConfig?.description ?? "Transfers in this custom category.";

  const [search, setSearch] = useState("");
  const [filter, setFilter] = useState<StatusFilter>("all");
  const [sort, setSort] = useState<"date" | "name" | "size" | "status">("date");

  const filtered = useMemo(() => {
    let list: Download[] = downloads;
    if (statusConfig?.status) list = list.filter((d) => d.status === statusConfig.status);
    if (category) list = list.filter((d) => d.category === category);
    if (filter !== "all") list = list.filter((d) => d.status === filter);
    if (search.trim()) {
      const q = search.toLowerCase();
      list = list.filter(
        (d) =>
          d.filename.toLowerCase().includes(q) ||
          d.url.toLowerCase().includes(q) ||
          d.category.toLowerCase().includes(q),
      );
    }
    const rank: Record<string, number> = {
      downloading: 0,
      seeding: 1,
      queued: 2,
      paused: 3,
      failed: 4,
      completed: 5,
      cancelled: 6,
    };
    return [...list].sort((a, b) => {
      switch (sort) {
        case "name":
          return a.filename.localeCompare(b.filename);
        case "size":
          return b.totalBytes - a.totalBytes;
        case "status":
          return rank[a.status] - rank[b.status] || b.createdAt.localeCompare(a.createdAt);
        default:
          return b.createdAt.localeCompare(a.createdAt);
      }
    });
  }, [downloads, statusConfig?.status, category, filter, search, sort]);

  const statusCounts = useMemo(() => {
    const base = category ? downloads.filter((d) => d.category === category) : downloads;
    return {
      all: base.length,
      downloading: base.filter((d) => d.status === "downloading").length,
      seeding: base.filter((d) => d.status === "seeding").length,
      queued: base.filter((d) => d.status === "queued").length,
      completed: base.filter((d) => d.status === "completed").length,
      paused: base.filter((d) => d.status === "paused").length,
      failed: base.filter((d) => d.status === "failed").length,
    };
  }, [downloads, category]);

  const totalSize = filtered.reduce((sum, d) => sum + d.totalBytes, 0);
  const pauseAll = async () => {
    try {
      await api.pauseAll();
      toast("All downloads paused", undefined, "success");
      setTimeout(() => void refreshDownloads(), 300);
    } catch (e) {
      toast("Could not pause", String(e), "error");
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
  const retryFailed = async () => {
    const failedItems = downloads.filter((d) => d.status === "failed");
    let ok = 0;
    for (const d of failedItems) {
      try {
        await api.retry(d.id);
        ok += 1;
      } catch {
        /* ignore individual failures */
      }
    }
    toast(ok > 0 ? `Retrying ${ok} download${ok === 1 ? "" : "s"}` : "Nothing to retry", undefined, ok ? "success" : "error");
    setTimeout(() => void refreshDownloads(), 500);
  };

  return (
    <div className="space-y-4">
      <PageHeader
        eyebrow={category ? "Category" : "Library"}
        title={title}
        description={description}
        actions={
          <>
            {statusConfig?.status !== "completed" && (
              <button className="btn btn-ghost" onClick={() => void pauseAll()}>
                <Pause size={13} /> Pause all
              </button>
            )}
            <button className="btn btn-ghost" onClick={() => void resumeAll()}>
              <Play size={13} /> Resume all
            </button>
            <button className="btn btn-primary" onClick={() => setAddOpen(true)}>
              <Plus size={14} /> New download
            </button>
          </>
        }
      />

      <div className="flex flex-wrap items-center gap-2">
        {!statusConfig?.status && (
          <Segmented
            value={filter}
            onChange={setFilter}
            options={[
              { value: "all", label: "All", count: statusCounts.all },
              { value: "downloading", label: "Active", count: statusCounts.downloading },
              { value: "seeding", label: "Seeding", count: statusCounts.seeding },
              { value: "queued", label: "Queued", count: statusCounts.queued },
              { value: "paused", label: "Paused", count: statusCounts.paused },
              { value: "completed", label: "Done", count: statusCounts.completed },
              { value: "failed", label: "Failed", count: statusCounts.failed },
            ]}
          />
        )}
        <div className="relative ml-auto w-[240px]">
          <Search size={13} className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-subtle" />
          <input
            className="input h-8 py-0 pl-8 pr-7 text-[11.5px]"
            placeholder="Search downloads…"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
          {search && (
            <button
              className="absolute right-2 top-1/2 -translate-y-1/2 text-subtle hover:text-[var(--text)]"
              onClick={() => setSearch("")}
            >
              <X size={12} />
            </button>
          )}
        </div>
        <select
          className="select h-8 !w-auto py-0 text-[11.5px]"
          value={sort}
          onChange={(e) => setSort(e.target.value as typeof sort)}
        >
          <option value="date">Newest first</option>
          <option value="name">Name</option>
          <option value="size">Largest first</option>
          <option value="status">Status</option>
        </select>
      </div>

      <div className="panel overflow-hidden">
        <div className="flex items-center justify-between border-b border-[var(--border)] px-3.5 py-2">
          <div className="flex items-center gap-2 text-[10.5px] text-subtle">
            <span className="font-medium text-muted">
              {filtered.length} item{filtered.length === 1 ? "" : "s"}
            </span>
            {totalSize > 0 && (
              <>
                <span className="text-[var(--border-strong)]">•</span>
                <span>{bytes(totalSize)} total</span>
              </>
            )}
          </div>
          <div className="flex items-center gap-2 text-[10px] text-subtle">
            {statusCounts.downloading > 0 && (
              <span className="chip border-sky-400/20 bg-sky-400/10 py-0 text-sky-300">
                <ArrowDownToLine size={9} /> {statusCounts.downloading} active
              </span>
            )}
            {statusCounts.failed > 0 && statusConfig?.status === "failed" && (
              <button className="btn h-6 px-2 text-[10px]" onClick={() => void retryFailed()}>
                <TriangleAlert size={10} /> Retry all failed
              </button>
            )}
          </div>
        </div>

        {filtered.length > 0 ? (
          <DownloadList items={filtered} />
        ) : (
          <EmptyState
            icon={
              page === "completed" ? (
                <CheckCheck size={20} />
              ) : page === "failed" ? (
                <TriangleAlert size={20} />
              ) : page === "queued" ? (
                <Clock3 size={20} />
              ) : category === "Videos" ? (
                <Film size={20} />
              ) : category === "Music" ? (
                <Music2 size={20} />
              ) : category === "Images" ? (
                <ImageIcon size={20} />
              ) : category === "Documents" ? (
                <FileText size={20} />
              ) : category === "Archives" ? (
                <Archive size={20} />
              ) : category === "Software" ? (
                <Package size={20} />
              ) : category ? (
                <Folder size={20} />
              ) : (
                <DownloadIcon size={20} />
              )
            }
            title={
              search
                ? "No matches"
                : page === "completed"
                  ? "No completed downloads yet"
                  : page === "failed"
                    ? "No failed downloads — nice"
                    : page === "paused"
                      ? "Nothing is paused"
                      : page === "queued"
                        ? "Queue is empty"
                        : category
                          ? `No ${category.toLowerCase()} downloads yet`
                          : "No downloads yet"
            }
            body={
              search
                ? "Try a different name, URL or category."
                : page === "failed"
                  ? "Transfers that cannot complete will be listed here with the exact error."
                  : "Add a link to start. FDMX automatically picks the right category and a fast connection plan."
            }
            action={
              !search ? (
                <button className="btn btn-primary" onClick={() => setAddOpen(true)}>
                  <Plus size={14} /> Add download
                </button>
              ) : undefined
            }
          />
        )}
      </div>

      {statusConfig?.status && filtered.length > 0 && (
        <div className="flex flex-wrap gap-1.5">
          {(["downloading", "seeding", "queued", "paused", "completed", "failed"] as const)
            .filter((s) => statusCounts[s] > 0 && s !== statusConfig.status)
            .map((s) => (
              <span key={s} className={`chip border ${statusTone(s)}`}>
                {statusLabel(s)}: {statusCounts[s]}
              </span>
            ))}
        </div>
      )}
    </div>
  );
}
