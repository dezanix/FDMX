import { useState } from "react";
import { AlertTriangle, Check, Copy, Loader2, RefreshCw, Terminal, Wrench } from "lucide-react";
import { useShallow } from "zustand/react/shallow";
import { useApp } from "../lib/store";
import type { ToolInfo } from "../lib/types";
import { Modal } from "./UI";

const DESCRIPTIONS: Record<string, string> = {
  FFmpeg: "Required for merging video and audio, remuxing streams and converting media.",
  "yt-dlp": "Required for downloading videos from YouTube, Vimeo, social media and other supported pages.",
};

export function MissingToolsModal() {
  const { tools, toolsOpen, setToolsOpen, refreshTools, toast } = useApp(
    useShallow((s) => ({
      tools: s.tools,
      toolsOpen: s.toolsOpen,
      setToolsOpen: s.setToolsOpen,
      refreshTools: s.refreshTools,
      toast: s.toast,
    })),
  );
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState<string | null>(null);

  const missing = tools
    ? [tools.ffmpeg, tools.ytDlp].filter((tool) => !tool.available)
    : [];
  const available = tools
    ? [tools.ffmpeg, tools.ytDlp].filter((tool) => tool.available)
    : [];

  const copy = async (tool: ToolInfo) => {
    try {
      await navigator.clipboard.writeText(tool.installCommand);
      setCopied(tool.name);
      toast("Install command copied", "Paste it into PowerShell and press Enter.", "success");
      setTimeout(() => setCopied((current) => (current === tool.name ? null : current)), 2000);
    } catch {
      toast("Clipboard unavailable", "Select the command text and copy it manually.", "error");
    }
  };

  const checkAgain = async () => {
    setBusy(true);
    try {
      const next = await refreshTools();
      if (next.allAvailable) {
        toast("Media tools ready", "FFmpeg and yt-dlp were detected.", "success");
      } else {
        const stillMissing = [next.ffmpeg, next.ytDlp]
          .filter((tool) => !tool.available)
          .map((tool) => tool.name)
          .join(" and ");
        toast("Still missing", `${stillMissing} was not found yet. Finish the install, then check again.`, "info");
      }
    } catch {
      // refreshTools already reports the error
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open={toolsOpen}
      onClose={() => setToolsOpen(false)}
      title="Optional media tools are missing"
      subtitle="FDMX detects FFmpeg and yt-dlp on your PC instead of bundling them."
      icon={<Wrench size={16} />}
      width="max-w-xl"
      footer={
        <>
          <button className="btn btn-ghost" onClick={() => setToolsOpen(false)}>
            Continue without tools
          </button>
          <button className="btn btn-primary" onClick={() => void checkAgain()} disabled={busy}>
            {busy ? <Loader2 size={13} className="animate-spin" /> : <RefreshCw size={13} />}
            Check again
          </button>
        </>
      }
    >
      <div className="space-y-3">
        <div className="flex items-start gap-2.5 rounded-xl border border-warning-border bg-warning-soft px-3 py-2.5 text-[11px] leading-relaxed text-warning">
          <AlertTriangle size={15} className="mt-0.5 shrink-0 text-warning" />
          <span>
            Normal downloads work without these tools. Install the missing ones in PowerShell (winget is
            included with Windows App Installer), then click <strong>Check again</strong>. No app restart is needed.
          </span>
        </div>

        {missing.map((tool) => (
          <div key={tool.name} className="rounded-2xl border border-[var(--border)] bg-[var(--surface-deep)] p-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <div className="text-[12px] font-semibold text-[var(--text)]">{tool.name}</div>
                <div className="mt-0.5 text-[10.5px] text-subtle">{DESCRIPTIONS[tool.name] ?? "Optional media tool."}</div>
              </div>
              <span className="chip border-warning-border bg-warning-soft text-warning">missing</span>
            </div>
            <div className="mt-2.5 flex items-start gap-2 rounded-xl border border-[var(--border)] bg-[var(--surface)] p-2.5 shadow-[var(--shadow-inset)]">
              <Terminal size={13} className="mt-0.5 shrink-0 text-subtle" />
              <code className="min-w-0 flex-1 select-all whitespace-pre-wrap break-all font-mono text-[10px] leading-relaxed text-muted">
                {tool.installCommand}
              </code>
              <button
                className="btn h-7 shrink-0 px-2 text-[10px]"
                onClick={() => void copy(tool)}
                aria-label={`Copy ${tool.name} install command`}
              >
                {copied === tool.name ? <Check size={12} className="text-success" /> : <Copy size={12} />}
                {copied === tool.name ? "Copied" : "Copy"}
              </button>
            </div>
          </div>
        ))}

        {available.length > 0 && (
          <div className="flex flex-wrap items-center gap-2 text-[10.5px] text-subtle">
            <span>Already detected:</span>
            {available.map((tool) => (
              <span key={tool.name} className="chip border-success-border bg-success-soft text-success">
                <Check size={10} /> {tool.name} {tool.version ? `· ${tool.version}` : ""}
              </span>
            ))}
          </div>
        )}
      </div>
    </Modal>
  );
}
