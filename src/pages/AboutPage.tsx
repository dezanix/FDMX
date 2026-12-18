import { useState } from "react";
import {
  ArrowDownToLine,
  CheckCircle2,
  Clipboard,
  Code2,
  Cpu,
  Database,
  ExternalLink,
  FolderOpen,
  Gauge,
  Globe,
  HeartHandshake,
  Layers,
  Lock,
  Monitor,
  Rocket,
  Server,
  ShieldCheck,
  Sparkles,
  Wifi,
  Zap,
} from "lucide-react";
import { useShallow } from "zustand/react/shallow";
import { api } from "../lib/api";
import { useApp } from "../lib/store";
import { bytes } from "../lib/format";
import { Logo } from "../components/Brand";
import { PageHeader } from "../components/UI";

const FEATURES = [
  { icon: <Zap size={14} />, title: "Segmented engine", body: "Up to 32 parallel connections per file with share-safe range requests." },
  { icon: <Gauge size={14} />, title: "Adaptive queue", body: "Priority scheduling, dynamic concurrency and token-bucket speed caps." },
  { icon: <ArrowDownToLine size={14} />, title: "True resume", body: "Crash-safe byte offsets persisted in SQLite WAL, with retry & backoff." },
  { icon: <Globe size={14} />, title: "Browser capture", body: "Native messaging for Chrome, Edge, Brave, Vivaldi, Opera, Firefox." },
  { icon: <Layers size={14} />, title: "HLS & DASH", body: "Stream detection, quality selection and resumable segment assembly." },
  { icon: <ShieldCheck size={14} />, title: "Integrity checks", body: "Optional MD5, SHA-1, SHA-256 or SHA-512 verification after download." },
  { icon: <Lock size={14} />, title: "DPAPI secrets", body: "Cookies and credentials encrypted with Windows Data Protection API." },
  { icon: <Database size={14} />, title: "Offline-first", body: "Local SQLite storage. No accounts, no cloud, no telemetry." },
];

export function AboutPage() {
  const { info, toast } = useApp(
    useShallow((s) => ({ info: s.info, toast: s.toast })),
  );
  const [copied, setCopied] = useState(false);

  const diagnostics = async () => {
    const text = [
      `FDMX ${info?.version ?? "1.0.0"}`,
      `Platform: ${info?.platform ?? navigator.platform}`,
      `Download dir: ${info?.downloadDir ?? "unknown"}`,
      `Free space: ${bytes(info?.freeSpace ?? 0)}`,
      `Library: ${info?.totalFiles ?? 0} files · ${bytes(info?.totalDownloaded ?? 0)}`,
      `FFmpeg: ${info?.ffmpegAvailable ? info.ffmpegPath : "not available"}`,
      `yt-dlp: ${info?.ytdlpAvailable ? info.ytdlpPath : "not available"}`,
      `Engine: Rust + Tauri 2 · React 18`,
    ].join("\n");
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      toast("Diagnostics copied", "Paste into a bug report if needed.", "success");
      setTimeout(() => setCopied(false), 2000);
    } catch {
      toast("Clipboard unavailable", undefined, "error");
    }
  };

  return (
    <div className="space-y-5">
      <PageHeader
        eyebrow="About"
        title="FAHIM DOWNLOAD MANAGER"
        description="A free, fast, local-first download manager built for Windows."
      />

      <div className="panel relative overflow-hidden">
        <div className="pointer-events-none absolute inset-0 bg-[radial-gradient(900px_300px_at_15%_-20%,rgb(var(--accent)/0.22),transparent_65%)]" />
        <div className="relative flex flex-col gap-5 p-6 md:flex-row md:items-center">
          <div className="shrink-0">
            <Logo size={74} className="drop-shadow-[0_18px_40px_rgba(0,0,0,0.5)]" />
          </div>
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <h2 className="font-display text-[22px] font-semibold tracking-tight text-[var(--text)]">
                FAHIM DOWNLOAD MANAGER
              </h2>
              <span className="chip border-[rgb(var(--accent)/0.3)] bg-[rgb(var(--accent)/0.1)] px-2 py-0.5 accent-text">
                v{info?.version ?? "1.0.0"}
              </span>
            </div>
            <p className="mt-1.5 max-w-xl text-[12px] leading-relaxed text-muted">
              FDMX is a modern download manager with a segmented transfer engine, real browser
              integration, media stream support and a carefully crafted interface. It is entirely
              free and runs offline.
            </p>
            <div className="mt-3 flex flex-wrap items-center gap-1.5">
              {[
                { icon: <Sparkles size={10} />, label: "Free forever" },
                { icon: <ShieldCheck size={10} />, label: "No ads" },
                { icon: <Wifi size={10} />, label: "No telemetry" },
                { icon: <Lock size={10} />, label: "Local-only" },
                { icon: <Code2 size={10} />, label: "Open source" },
              ].map((b) => (
                <span key={b.label} className="chip px-2 py-0.5">
                  {b.icon}
                  {b.label}
                </span>
              ))}
            </div>
          </div>
          <div className="shrink-0 rounded-2xl border border-[rgb(var(--accent)/0.35)] bg-[rgb(var(--accent)/0.08)] px-5 py-4 text-center">
            <div className="text-[9.5px] font-semibold uppercase tracking-[0.22em] text-subtle">Developed by</div>
            <div className="mt-1 font-display text-[26px] font-bold leading-none tracking-[0.08em] accent-text">
              FAHIM
            </div>
            <div className="mt-1.5 text-[9px] uppercase tracking-[0.18em] text-subtle">Crafted with care</div>
          </div>
        </div>
        <div className="relative grid grid-cols-2 gap-px border-t border-[var(--border)] bg-[var(--border)] sm:grid-cols-5">
          {[
            { label: "Files managed", value: String(info?.totalFiles ?? 0) },
            { label: "Downloaded", value: bytes(info?.totalDownloaded ?? 0) },
            { label: "Free space", value: bytes(info?.freeSpace ?? 0) },
            { label: "FFmpeg", value: info?.ffmpegAvailable ? "available" : "optional" },
            { label: "yt-dlp", value: info?.ytdlpAvailable ? "available" : "optional" },
          ].map((s) => (
            <div key={s.label} className="bg-[var(--panel)] px-4 py-3">
              <div className="font-display text-[17px] font-semibold text-[var(--text)] tabular">{s.value}</div>
              <div className="text-[9.5px] uppercase tracking-[0.12em] text-subtle">{s.label}</div>
            </div>
          ))}
        </div>
      </div>

      <div className="grid grid-cols-1 gap-3 lg:grid-cols-3">
        <div className="panel p-4 lg:col-span-2">
          <div className="flex items-center gap-2">
            <Rocket size={14} className="accent-text" />
            <h3 className="text-[12.5px] font-semibold text-[var(--text)]">What makes it fast</h3>
          </div>
          <div className="mt-3 grid grid-cols-1 gap-2 sm:grid-cols-2">
            {FEATURES.map((f) => (
              <div key={f.title} className="flex items-start gap-2 rounded-xl border border-[var(--border)] bg-[var(--panel)] p-2.5">
                <span className="mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-md bg-[rgb(var(--accent)/0.12)] accent-text">
                  {f.icon}
                </span>
                <div>
                  <div className="text-[11.5px] font-medium text-[var(--text)]">{f.title}</div>
                  <div className="mt-0.5 text-[10px] leading-snug text-subtle">{f.body}</div>
                </div>
              </div>
            ))}
          </div>
        </div>

        <div className="space-y-3">
          <div className="panel p-4">
            <div className="flex items-center gap-2">
              <Cpu size={14} className="accent-text" />
              <h3 className="text-[12.5px] font-semibold text-[var(--text)]">System</h3>
            </div>
            <div className="mt-2.5 space-y-1.5 text-[10.5px]">
              <InfoRow label="Platform" value={info?.platform ?? "windows"} />
              <InfoRow label="Engine" value="Rust · Tokio" />
              <InfoRow label="Interface" value="React 18 · Tauri 2" />
              <InfoRow label="Storage" value="SQLite (WAL)" />
              <InfoRow label="FFmpeg" value={info?.ffmpegAvailable ? "detected" : "not installed"} />
              <InfoRow label="yt-dlp" value={info?.ytdlpAvailable ? "detected" : "not installed"} />
              <InfoRow label="Download folder" value={info?.downloadDir ?? "—"} mono />
            </div>
          </div>

          <div className="panel p-4">
            <div className="flex items-center gap-2">
              <Server size={14} className="accent-text" />
              <h3 className="text-[12.5px] font-semibold text-[var(--text)]">Native host</h3>
            </div>
            <div className="mt-2.5 space-y-1.5 text-[10.5px]">
              <InfoRow label="Host name" value="com.fdmx.host" mono />
              <InfoRow label="Chromium ID" value="lkedaokdnhegebgmpfedkocejfppiffm" mono />
              <InfoRow label="Firefox ID" value="fdmx@fahim.dev" mono />
            </div>
          </div>
        </div>
      </div>

      <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
        <div className="panel p-4">
          <div className="flex items-center gap-2">
            <Monitor size={14} className="accent-text" />
            <h3 className="text-[12.5px] font-semibold text-[var(--text)]">Open source & privacy</h3>
          </div>
          <p className="mt-2 text-[11px] leading-relaxed text-muted">
            FDMX stores everything on your machine — settings, queue state, history and credentials.
            There are no analytics, no advertising identifiers and no remote accounts. Credentials are
            protected with the Windows DPAPI under your user profile.
          </p>
          <div className="mt-3 flex flex-wrap items-center gap-1.5">
            <button
              className="btn h-7 px-2.5 text-[10.5px]"
              onClick={() => void diagnostics()}
            >
              {copied ? <CheckCircle2 size={12} className="text-emerald-300" /> : <Clipboard size={12} />}
              {copied ? "Copied" : "Copy diagnostics"}
            </button>
            <button
              className="btn h-7 px-2.5 text-[10.5px]"
              onClick={() => {
                void api.revealPath(info?.downloadDir ?? "");
              }}
            >
              <FolderOpen size={12} /> Open downloads folder
            </button>
            <button
              className="btn h-7 px-2.5 text-[10.5px]"
              onClick={() => {
                void api.openPath("https://github.com/anomalyco/opencode/issues");
              }}
            >
              <ExternalLink size={12} /> Report an issue
            </button>
          </div>
        </div>

        <div className="panel relative overflow-hidden p-4">
          <div className="pointer-events-none absolute inset-0 bg-[radial-gradient(500px_200px_at_90%_110%,rgb(var(--accent)/0.14),transparent_60%)]" />
          <div className="relative">
            <div className="flex items-center gap-2">
              <HeartHandshake size={14} className="accent-text" />
              <h3 className="text-[12.5px] font-semibold text-[var(--text)]">Credits</h3>
            </div>
            <p className="mt-2 text-[11px] leading-relaxed text-muted">
              Built with Rust, Tauri, React, Tailwind CSS, rusqlite, and reqwest. FFmpeg and yt-dlp are optional runtime-detected tools.
              Interface typefaces: Inter and Space Grotesk. Icons: Lucide.
            </p>
            <div className="mt-3 rounded-xl border border-[rgb(var(--accent)/0.3)] bg-[rgb(var(--accent)/0.07)] px-3 py-2.5">
              <div className="text-[9px] font-semibold uppercase tracking-[0.2em] text-subtle">
                Designed &amp; developed by
              </div>
              <div className="mt-0.5 font-display text-[18px] font-bold tracking-[0.12em] accent-text">FAHIM</div>
              <div className="mt-0.5 text-[9.5px] text-subtle">FAHIM DOWNLOAD MANAGER · FDMX</div>
            </div>
            <div className="mt-3 flex items-center gap-1.5 text-[9px] text-subtle">
              <span className={`h-1.5 w-1.5 rounded-full ${info?.ffmpegAvailable && info?.ytdlpAvailable ? "bg-emerald-400" : "bg-amber-400"}`} />
              {info?.ffmpegAvailable && info?.ytdlpAvailable
                ? "FFmpeg and yt-dlp detected"
                : "Install FFmpeg and yt-dlp in Settings → Media"}
            </div>
          </div>
        </div>
      </div>

      <div className="text-center text-[9.5px] text-subtle">
        © {new Date().getFullYear()} FDMX · Developed by MH Fahim · Free to use
      </div>
    </div>
  );
}

function InfoRow({ label, value, mono }: { label: string; value: string; mono?: boolean }) {
  return (
    <div className="flex items-center justify-between gap-2">
      <span className="shrink-0 text-subtle">{label}</span>
      <span className={`truncate text-right text-muted ${mono ? "font-mono text-[9.5px]" : ""}`} title={value}>
        {value}
      </span>
    </div>
  );
}
