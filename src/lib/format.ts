export function bytes(value: number | null | undefined, decimals = 1): string {
  if (value == null || !Number.isFinite(value) || value <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB", "PB"];
  let v = value;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  if (i === 0) return `${Math.round(v)} B`;
  return `${v.toFixed(decimals)} ${units[i]}`;
}

export function speed(value: number | null | undefined): string {
  if (!value || value <= 0) return "0 KB/s";
  if (value >= 1024 * 1024) return `${(value / (1024 * 1024)).toFixed(2)} MB/s`;
  return `${(value / 1024).toFixed(1)} KB/s`;
}

export function compactSpeed(value: number | null | undefined): { value: string; unit: string } {
  if (!value || value <= 0) return { value: "0.0", unit: "KB/s" };
  if (value >= 1024 * 1024) return { value: (value / (1024 * 1024)).toFixed(2), unit: "MB/s" };
  return { value: (value / 1024).toFixed(1), unit: "KB/s" };
}

export function eta(seconds: number | null | undefined): string {
  if (seconds == null || !Number.isFinite(seconds) || seconds <= 0) return "—";
  if (seconds > 86400 * 2) return "> 2 days";
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = Math.floor(seconds % 60);
  if (h > 0) return `${h}h ${m}m`;
  if (m > 0) return `${m}m ${s}s`;
  return `${s}s`;
}

export function duration(seconds: number | null | undefined): string {
  if (seconds == null || !Number.isFinite(seconds) || seconds <= 0) return "—";
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = Math.floor(seconds % 60);
  if (h > 0) return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  return `${m}:${String(s).padStart(2, "0")}`;
}

export function pct(downloaded: number, total: number): number {
  if (!total || total <= 0) return 0;
  return Math.max(0, Math.min(100, (downloaded / total) * 100));
}

export function timeAgo(iso?: string | null): string {
  if (!iso) return "—";
  const then = new Date(iso).getTime();
  if (!Number.isFinite(then)) return "—";
  const diff = Date.now() - then;
  if (diff < 45_000) return "just now";
  const mins = Math.floor(diff / 60_000);
  if (mins < 60) return `${mins}m ago`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.floor(hours / 24);
  if (days < 30) return `${days}d ago`;
  return new Date(iso).toLocaleDateString();
}

export function dateTime(iso?: string | null): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "—";
  return d.toLocaleString(undefined, {
    year: "numeric",
    month: "short",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function statusLabel(status: string): string {
  switch (status) {
    case "downloading":
      return "Downloading";
    case "seeding":
      return "Seeding";
    case "queued":
      return "Queued";
    case "paused":
      return "Paused";
    case "completed":
      return "Completed";
    case "failed":
      return "Failed";
    case "cancelled":
      return "Cancelled";
    default:
      return status;
  }
}

export function statusTone(status: string): string {
  switch (status) {
    case "downloading":
      return "text-info bg-info-soft border-info-border";
    case "seeding":
      return "text-primary-strong bg-primary-soft border-primary-border";
    case "queued":
      return "text-warning bg-warning-soft border-warning-border";
    case "paused":
      return "text-muted bg-[var(--surface-deep)] border-[var(--border)]";
    case "completed":
      return "text-success bg-success-soft border-success-border";
    case "failed":
      return "text-danger bg-danger-soft border-danger-border";
    default:
      return "text-muted bg-[var(--surface-deep)] border-[var(--border)]";
  }
}

export function hostname(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return url.replace(/^https?:\/\//, "").split("/")[0] || url;
  }
}

export function fileIcon(category: string): string {
  switch (category) {
    case "Videos":
      return "film";
    case "Music":
      return "music";
    case "Images":
      return "image";
    case "Documents":
      return "doc";
    case "Software":
      return "apps";
    case "Archives":
      return "archive";
    default:
      return "file";
  }
}

export function parseSpeedInput(text: string): number | null {
  const cleaned = text.trim().toLowerCase();
  if (!cleaned) return null;
  const num = parseFloat(cleaned.replace(/[^0-9.]/g, ""));
  if (!Number.isFinite(num) || num <= 0) return null;
  if (cleaned.includes("mb")) return Math.round(num * 1024 * 1024);
  if (cleaned.includes("gb")) return Math.round(num * 1024 * 1024 * 1024);
  return Math.round(num * 1024);
}

export function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value));
}
