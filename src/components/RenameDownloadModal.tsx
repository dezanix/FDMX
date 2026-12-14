import { useEffect, useState } from "react";
import { Download, FilePenLine, Loader2 } from "lucide-react";
import { useShallow } from "zustand/react/shallow";
import { api } from "../lib/api";
import { useApp } from "../lib/store";
import { Modal } from "./UI";

export function RenameDownloadModal() {
  const { request, settings, closeRename, toast, refreshDownloads } = useApp(
    useShallow((s) => ({
      request: s.renameRequest,
      settings: s.settings,
      closeRename: s.closeRename,
      toast: s.toast,
      refreshDownloads: s.refreshDownloads,
    })),
  );
  const [filename, setFilename] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!request) return;
    setFilename(request.filename || "");
    setBusy(false);
    setError(null);
  }, [request]);

  const close = () => {
    if (!busy) closeRename();
  };

  const submit = async () => {
    if (!request || busy) return;
    setBusy(true);
    setError(null);
    try {
      const name = filename.trim();
      const download = await api.addDownload({
        ...request.request,
        filename: name || undefined,
        directory: undefined,
      });
      toast("Download queued", download.filename, "success");
      closeRename();
      void refreshDownloads();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open={!!request}
      onClose={close}
      title="Rename download"
      subtitle={request?.request.title || request?.request.url}
      icon={<FilePenLine size={16} />}
      width="max-w-md"
      footer={
        <>
          <button className="btn btn-ghost" onClick={close} disabled={busy}>
            Cancel
          </button>
          <button className="btn btn-primary" onClick={() => void submit()} disabled={busy}>
            {busy ? <Loader2 size={14} className="animate-spin" /> : <Download size={14} />}
            Start download
          </button>
        </>
      }
    >
      <div className="space-y-3">
        <div>
          <label className="label">File name</label>
          <input
            className="input"
            value={filename}
            onChange={(e) => setFilename(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void submit();
            }}
            autoFocus
            spellCheck={false}
          />
        </div>
        {settings?.downloadDir && (
          <div className="rounded-lg border border-[var(--border)] bg-[var(--panel)] px-2.5 py-2 text-[10.5px] text-subtle">
            Saves to <span className="font-mono text-muted">{settings.downloadDir}</span>
          </div>
        )}
        <div className="text-[10.5px] text-subtle">
          If this name already exists, FDMX will save it as <span className="font-mono">name (1).ext</span>.
        </div>
        {error && (
          <div className="rounded-lg border border-rose-400/25 bg-rose-500/10 px-2.5 py-1.5 text-[11px] text-rose-300">
            {error}
          </div>
        )}
      </div>
    </Modal>
  );
}