import { useEffect, useId, type ReactNode } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { AlertCircle, CheckCircle2, Info, X } from "lucide-react";
import { useShallow } from "zustand/react/shallow";
import { useApp } from "../lib/store";

export function ProgressBar({
  value,
  total,
  status = "downloading",
  className = "",
}: {
  value: number;
  total: number;
  status?: string;
  className?: string;
}) {
  const percent = total > 0 ? Math.max(0, Math.min(100, (value / total) * 100)) : 0;
  const tone =
    status === "completed" ? "success" : status === "failed" ? "danger" : "";
  return (
    <div className={`progress-track ${className}`}>
      <div
        className={`progress-fill ${tone} ${status === "downloading" && percent > 0 ? "animated" : ""}`}
        style={{ width: `${percent}%` }}
      />
    </div>
  );
}

export function StatCard({
  icon,
  label,
  value,
  sub,
  tone = "accent",
  onClick,
}: {
  icon: ReactNode;
  label: string;
  value: string;
  sub?: string;
  tone?: "accent" | "sky" | "emerald" | "amber" | "rose";
  onClick?: () => void;
}) {
  const tones: Record<string, string> = {
    accent: "text-[rgb(var(--accent))] bg-[rgb(var(--accent)/0.12)] border-[rgb(var(--accent)/0.2)]",
    sky: "text-sky-300 bg-sky-400/10 border-sky-400/20",
    emerald: "text-emerald-300 bg-emerald-400/10 border-emerald-400/20",
    amber: "text-amber-300 bg-amber-400/10 border-amber-400/20",
    rose: "text-rose-300 bg-rose-400/10 border-rose-400/20",
  };
  const Tag = onClick ? "button" : "div";
  return (
    <Tag
      onClick={onClick}
      className={`panel panel-hover relative overflow-hidden p-4 text-left ${onClick ? "cursor-pointer" : ""}`}
    >
      <div className="flex items-start justify-between">
        <div className={`flex h-9 w-9 items-center justify-center rounded-xl border ${tones[tone]}`}>
          {icon}
        </div>
      </div>
      <div className="mt-3 stat-num font-display text-[22px] font-semibold leading-none text-[var(--text)]">
        {value}
      </div>
      <div className="mt-1.5 flex items-center gap-1.5">
        <span className="text-[11px] font-medium text-muted">{label}</span>
        {sub && <span className="text-[10px] text-subtle">· {sub}</span>}
      </div>
    </Tag>
  );
}

export function SpeedGraph({
  data,
  height = 132,
  live,
  unit = "MB/s",
}: {
  data: { t: number; v: number }[];
  height?: number;
  live: boolean;
  unit?: string;
}) {
  const gid = useId().replace(/:/g, "");
  const width = 640;
  const pad = 6;
  const peak = Math.max(1, ...data.map((d) => d.v));
  const points = data.length > 1 ? data : [{ t: Date.now() - 1000, v: 0 }, { t: Date.now(), v: 0 }];
  const minT = points[0].t;
  const maxT = points[points.length - 1].t || minT + 1;
  const span = Math.max(1, maxT - minT);
  const x = (t: number) => pad + ((t - minT) / span) * (width - pad * 2);
  const y = (v: number) => height - pad - (v / peak) * (height - pad * 2 - 6);
  const line = points.map((p, i) => `${i === 0 ? "M" : "L"}${x(p.t).toFixed(1)},${y(p.v).toFixed(1)}`).join(" ");
  const area = `${line} L${x(maxT).toFixed(1)},${height - pad} L${x(minT).toFixed(1)},${height - pad} Z`;
  const current = points[points.length - 1]?.v ?? 0;
  const display = current >= 1024 * 1024 ? (current / (1024 * 1024)).toFixed(2) : (current / 1024).toFixed(1);
  const displayUnit = current >= 1024 * 1024 ? "MB/s" : "KB/s";

  return (
    <div className="relative">
      <svg viewBox={`0 0 ${width} ${height}`} className="w-full" style={{ height }} preserveAspectRatio="none">
        <defs>
          <linearGradient id={`sg-${gid}`} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="rgb(var(--accent))" stopOpacity="0.34" />
            <stop offset="100%" stopColor="rgb(var(--accent))" stopOpacity="0" />
          </linearGradient>
        </defs>
        {[0.25, 0.5, 0.75].map((f) => (
          <line
            key={f}
            x1={pad}
            x2={width - pad}
            y1={pad + (height - pad * 2) * f}
            y2={pad + (height - pad * 2) * f}
            stroke="var(--border)"
            strokeDasharray="3 5"
            strokeWidth="1"
          />
        ))}
        <path d={area} fill={`url(#sg-${gid})`} />
        <path
          d={line}
          fill="none"
          stroke="rgb(var(--accent))"
          strokeWidth="2"
          strokeLinecap="round"
          strokeLinejoin="round"
          vectorEffect="non-scaling-stroke"
        />
        <circle cx={x(points[points.length - 1].t)} cy={y(current)} r="3" fill="rgb(var(--accent))">
          {live && <animate attributeName="opacity" values="1;0.35;1" dur="1.6s" repeatCount="indefinite" />}
        </circle>
      </svg>
      <div className="pointer-events-none absolute left-1 top-0">
        <div className="flex items-baseline gap-1">
          <span className="font-display text-[26px] font-semibold leading-none text-[var(--text)] tabular">
            {display}
          </span>
          <span className="text-[11px] font-medium text-subtle">{displayUnit}</span>
        </div>
        <div className="mt-1 flex items-center gap-1.5 text-[10px] font-medium text-subtle">
          <span className={`h-1.5 w-1.5 rounded-full ${live ? "bg-emerald-400" : "bg-slate-500"}`} />
          {live ? "Live throughput" : "Idle"} · peak {(peak / 1024 / 1024).toFixed(1)} MB/s
        </div>
      </div>
      <div className="pointer-events-none absolute right-2 top-0 text-[9px] font-medium uppercase tracking-[0.14em] text-subtle">
        {unit}
      </div>
    </div>
  );
}

export function Modal({
  open,
  onClose,
  title,
  subtitle,
  children,
  footer,
  width = "max-w-2xl",
  icon,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  subtitle?: string;
  children: ReactNode;
  footer?: ReactNode;
  width?: string;
  icon?: ReactNode;
}) {
  useEffect(() => {
    if (!open) return;
    const handler = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [open, onClose]);

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          className="modal-backdrop fixed inset-0 z-50 flex items-start justify-center overflow-y-auto p-6 pt-[7vh]"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) onClose();
          }}
        >
          <motion.div
            className={`panel-strong w-full ${width} overflow-hidden`}
            initial={{ opacity: 0, y: 14, scale: 0.985 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 10, scale: 0.99 }}
            transition={{ type: "spring", stiffness: 380, damping: 32 }}
          >
            <div className="flex items-start gap-3 border-b border-[var(--border)] px-5 py-4">
              {icon && (
                <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border border-[rgb(var(--accent)/0.25)] bg-[rgb(var(--accent)/0.12)] text-[rgb(var(--accent))]">
                  {icon}
                </div>
              )}
              <div className="min-w-0 flex-1">
                <h2 className="font-display text-[15px] font-semibold text-[var(--text)]">{title}</h2>
                {subtitle && <p className="mt-0.5 text-[12px] text-muted">{subtitle}</p>}
              </div>
              <button className="icon-btn" onClick={onClose} aria-label="Close">
                <X size={15} />
              </button>
            </div>
            <div className="max-h-[68vh] overflow-y-auto px-5 py-4">{children}</div>
            {footer && (
              <div className="flex items-center justify-end gap-2 border-t border-[var(--border)] bg-[var(--panel)] px-5 py-3">
                {footer}
              </div>
            )}
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}

export function Toggle({
  checked,
  onChange,
  disabled,
}: {
  checked: boolean;
  onChange: (value: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`relative h-[22px] w-[38px] shrink-0 rounded-full border transition-colors ${
        checked
          ? "border-[rgb(var(--accent)/0.6)] bg-[rgb(var(--accent))]"
          : "border-[var(--border-strong)] bg-white/10"
      } ${disabled ? "opacity-40" : ""}`}
    >
      <span
        className={`absolute top-[2px] h-[16px] w-[16px] rounded-full bg-white shadow transition-all ${
          checked ? "left-[18px]" : "left-[2px]"
        }`}
      />
    </button>
  );
}

export function EmptyState({
  icon,
  title,
  body,
  action,
}: {
  icon: ReactNode;
  title: string;
  body?: string;
  action?: ReactNode;
}) {
  return (
    <div className="flex flex-col items-center justify-center px-6 py-16 text-center">
      <div className="flex h-14 w-14 items-center justify-center rounded-2xl border border-[var(--border)] bg-[var(--panel)] text-muted">
        {icon}
      </div>
      <h3 className="mt-4 font-display text-[14px] font-semibold text-[var(--text)]">{title}</h3>
      {body && <p className="mt-1 max-w-sm text-[12px] leading-relaxed text-muted">{body}</p>}
      {action && <div className="mt-4">{action}</div>}
    </div>
  );
}

export function PageHeader({
  eyebrow,
  title,
  description,
  actions,
  children,
}: {
  eyebrow?: string;
  title: string;
  description?: string;
  actions?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <div className="fade-in">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          {eyebrow && (
            <div className="mb-1 text-[10px] font-semibold uppercase tracking-[0.2em] accent-text">{eyebrow}</div>
          )}
          <h1 className="font-display text-[24px] font-semibold leading-tight tracking-[-0.01em] text-[var(--text)]">
            {title}
          </h1>
          {description && <p className="mt-1 max-w-2xl text-[12.5px] text-muted">{description}</p>}
        </div>
        {actions && <div className="flex items-center gap-2">{actions}</div>}
      </div>
      {children}
    </div>
  );
}

export function Segmented<T extends string>({
  value,
  options,
  onChange,
}: {
  value: T;
  options: { value: T; label: string; count?: number }[];
  onChange: (value: T) => void;
}) {
  return (
    <div className="inline-flex items-center gap-0.5 rounded-xl border border-[var(--border)] bg-[var(--panel)] p-1">
      {options.map((opt) => (
        <button
          key={opt.value}
          onClick={() => onChange(opt.value)}
          className={`rounded-lg px-3 py-1.5 text-[11.5px] font-medium transition-all ${
            value === opt.value
              ? "bg-[rgb(var(--accent)/0.18)] text-[var(--text)] shadow-sm"
              : "text-muted hover:text-[var(--text)]"
          }`}
        >
          {opt.label}
          {opt.count != null && <span className="ml-1.5 text-[10px] text-subtle">{opt.count}</span>}
        </button>
      ))}
    </div>
  );
}

export function Toasts() {
  const { toasts, dismissToast } = useApp(
    useShallow((s) => ({ toasts: s.toasts, dismissToast: s.dismissToast })),
  );
  const toneIcon = {
    info: <Info size={15} className="text-sky-300" />,
    success: <CheckCircle2 size={15} className="text-emerald-300" />,
    error: <AlertCircle size={15} className="text-rose-300" />,
  };
  return (
    <div className="pointer-events-none fixed bottom-4 right-4 z-[60] flex w-[320px] flex-col gap-2">
      <AnimatePresence>
        {toasts.map((t) => (
          <motion.div
            key={t.id}
            initial={{ opacity: 0, y: 12, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 8, scale: 0.98 }}
            className="panel-strong pointer-events-auto flex items-start gap-2.5 p-3"
          >
            <div className="mt-0.5">{toneIcon[t.tone]}</div>
            <div className="min-w-0 flex-1">
              <div className="text-[12px] font-semibold text-[var(--text)]">{t.title}</div>
              {t.body && <div className="mt-0.5 break-words text-[11px] leading-relaxed text-muted">{t.body}</div>}
            </div>
            <button className="icon-btn h-6 w-6" onClick={() => dismissToast(t.id)}>
              <X size={12} />
            </button>
          </motion.div>
        ))}
      </AnimatePresence>
    </div>
  );
}

