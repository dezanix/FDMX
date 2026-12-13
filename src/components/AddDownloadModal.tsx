import { useEffect, useMemo, useState } from "react";
import {
  ChevronDown,
  Clipboard,
  Download,
  FileUp,
  FolderOpen,
  Gauge,
  Loader2,
  ScanSearch,
  Settings2,
  ShieldCheck,
  Sparkles,
} from "lucide-react";
import { useShallow } from "zustand/react/shallow";
import { api } from "../lib/api";
import { useApp } from "../lib/store";
import { clamp, parseSpeedInput } from "../lib/format";
import type { TorrentFileChoice } from "../lib/types";
import { Modal, Toggle } from "./UI";

const BUILTIN_CATEGORIES = ["Videos", "Music", "Images", "Documents", "Software", "Archives", "Other"];

export function AddDownloadModal() {
  const { open, prefill, settings, categories, setAddOpen, openMedia, toast, refreshDownloads } = useApp(
    useShallow((s) => ({
      open: s.addOpen,
      prefill: s.addPrefill,
      settings: s.settings,
      categories: s.categories,
      setAddOpen: s.setAddOpen,
      openMedia: s.openMedia,
      toast: s.toast,
      refreshDownloads: s.refreshDownloads,
    })),
  );

  const [urls, setUrls] = useState("");
  const [filename, setFilename] = useState("");
  const [directory, setDirectory] = useState("");
  const [category, setCategory] = useState("Auto");
  const [priority, setPriority] = useState(5);
  const [connections, setConnections] = useState(8);
  const [speedLimit, setSpeedLimit] = useState("");
  const [startNow, setStartNow] = useState(true);
  const [advanced, setAdvanced] = useState(false);
  const [referer, setReferer] = useState("");
  const [userAgent, setUserAgent] = useState("");
  const [cookies, setCookies] = useState("");
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [checksumAlgorithm, setChecksumAlgorithm] = useState("");
  const [checksumExpected, setChecksumExpected] = useState("");
  const [torrentFile, setTorrentFile] = useState<TorrentFileChoice | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setUrls(prefill || "");
    setFilename("");
    setDirectory(settings?.downloadDir ?? "");
    setCategory("Auto");
    setPriority(settings?.defaultPriority ?? 5);
    setConnections(settings?.maxConnections ?? 8);
    setSpeedLimit("");
    setStartNow(true);
    setAdvanced(false);
    setReferer("");
    setUserAgent(settings?.userAgent ?? "");
    setCookies("");
    setUsername("");
    setPassword("");
    setChecksumAlgorithm("");
    setChecksumExpected("");
    setTorrentFile(null);
    setError(null);
    setBusy(false);
  }, [open, prefill, settings]);

  const parsed = useMemo(
    () =>
      urls
        .split(/\r?\n/)
        .map((u) => u.trim())
        .filter(Boolean),
    [urls],
  );
  const multiple = parsed.length > 1;
  const hasInput = parsed.length > 0 || torrentFile !== null;
  const categoryNames = useMemo(() => {
    const names = new Set(BUILTIN_CATEGORIES);
    for (const c of categories) names.add(c.name);
    return Array.from(names);
  }, [categories]);

  const close = () => setAddOpen(false);

  const paste = async () => {
    try {
      const text = await navigator.clipboard.readText();
      if (text) {
        setUrls((prev) => (prev ? `${prev.replace(/\s*$/, "")}\n${text.trim()}` : text.trim()));
      }
    } catch {
      toast("Clipboard unavailable", "Paste the link manually with Ctrl+V.", "error");
    }
  };

  const pickFolder = async () => {
    try {
      const dir = await api.pickDirectory();
      if (dir) setDirectory(dir);
    } catch (e) {
      toast("Could not open folder picker", String(e), "error");
    }
  };

  const pickTorrent = async () => {
    try {
      const file = await api.chooseTorrentFile();
      if (!file) return;
      setTorrentFile(file);
      setUrls("");
      setError(null);
    } catch (e) {
      toast("Could not open the torrent file", String(e), "error");
    }
  };

  useEffect(() => {
    if (!open || !settings?.askDownloadDir) return;
    const timer = window.setTimeout(() => {
      void api
        .pickDirectory()
        .then((dir) => {
          if (dir) setDirectory(dir);
        })
        .catch(() => undefined);
    }, 120);
    return () => window.clearTimeout(timer);
  }, [open, settings?.askDownloadDir]);

  const inspectQuality = () => {
    const url = parsed[0];
    if (!url) {
      setError("Enter a media URL first.");
      return;
    }
    setAddOpen(false);
    openMedia({
      url,
      filename: filename.trim() || undefined,
      directory: directory || undefined,
      category: category === "Auto" ? undefined : category,
      priority,
      startNow,
      referer: referer || undefined,
      userAgent: userAgent || undefined,
      cookies: cookies || undefined,
    });
  };

  const submit = async () => {
    if (parsed.length === 0 && !torrentFile) {
      setError("Enter a download URL or choose a .torrent file.");
      return;
    }
    const invalid = parsed.find((u) => !/^(https?:\/\/|magnet:)/i.test(u));
    if (invalid) {
      setError(`Only HTTP, HTTPS and magnet links are supported: ${invalid.slice(0, 80)}`);
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const limit = speedLimit ? parseSpeedInput(speedLimit) : null;
      if (torrentFile) {
        await api.addDownload({
          url: "",
          torrentData: torrentFile.data,
          torrentName: torrentFile.name,
          kind: "torrent",
          directory: directory || undefined,
          category: category === "Auto" ? undefined : category,
          priority,
          speedLimit: limit ?? undefined,
          startNow,
        });
        toast("Torrent added", torrentFile.name, "success");
      } else if (!multiple) {
        const magnet = /^magnet:/i.test(parsed[0]);
        if (!magnet && settings?.askVideoQuality && (await api.isSitePage(parsed[0]))) {
          setAddOpen(false);
          openMedia({
            url: parsed[0],
            filename: filename.trim() || undefined,
            directory: directory || undefined,
            category: category === "Auto" ? undefined : category,
            priority,
            startNow,
            referer: referer || undefined,
            userAgent: userAgent || undefined,
            cookies: cookies || undefined,
          });
          return;
        }
        await api.addDownload({
          url: parsed[0],
          filename: filename.trim() || undefined,
          directory: directory || undefined,
          category: category === "Auto" ? undefined : category,
          priority,
          connections,
          speedLimit: limit ?? undefined,
          startNow,
          kind: magnet ? "torrent" : undefined,
          referer: referer || undefined,
          userAgent: userAgent || undefined,
          cookies: cookies || undefined,
          username: username || undefined,
          password: password || undefined,
          checksum:
            checksumAlgorithm && checksumExpected
              ? { algorithm: checksumAlgorithm, expected: checksumExpected.trim() }
              : undefined,
        });
        toast("Download added", "FDMX is preparing your transfer.", "success");
      } else {
        const result = await api.addUrls(parsed, directory || undefined, startNow);
        toast(
          `${result.added} download${result.added === 1 ? "" : "s"} added`,
          result.errors.length ? result.errors.join(" · ") : "Batch queued successfully.",
          result.added > 0 ? "success" : "error",
        );
      }
      await refreshDownloads();
      close();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={close}
      title="New download"
      subtitle="Add links, choose options, and FDMX handles the rest securely."
      icon={<Download size={16} />}
      width="max-w-2xl"
      footer={
        <>
          <div className="mr-auto flex items-center gap-2 text-[11px] text-subtle">
            {torrentFile ? (
              <span className="truncate">Torrent: {torrentFile.name}</span>
            ) : (
              parsed.length > 0 && (
                <span>
                  {parsed.length} link{parsed.length === 1 ? "" : "s"} ready
                </span>
              )
            )}
          </div>
          <button className="btn btn-ghost" onClick={close}>
            Cancel
          </button>
          <button className="btn btn-primary" onClick={() => void submit()} disabled={busy || !hasInput}>
            {busy ? <Loader2 size={14} className="animate-spin" /> : <Download size={14} />}
            {multiple ? `Add ${parsed.length} downloads` : torrentFile ? "Start torrent" : "Start download"}
          </button>
        </>
      }
    >
      <div className="space-y-4">
        <div>
          <div className="mb-1.5 flex items-center justify-between">
            <label className="label mb-0">Links (one per line)</label>
            <div className="flex items-center gap-1">
              <button className="btn h-6 px-2 text-[10px]" onClick={() => void paste()} type="button">
                <Clipboard size={11} /> Paste
              </button>
              <button className="btn h-6 px-2 text-[10px]" onClick={() => void pickTorrent()} type="button">
                <FileUp size={11} /> .torrent
              </button>
              {parsed.length === 1 && !/^magnet:/i.test(parsed[0]) && (
                <button className="btn h-6 px-2 text-[10px]" onClick={inspectQuality} type="button">
                  <ScanSearch size={11} /> Choose media quality
                </button>
              )}
            </div>
          </div>
          <textarea
            className="textarea min-h-[88px] resize-y font-mono text-[11.5px] leading-relaxed"
            placeholder={"https://example.com/file.zip\nmagnet:?xt=urn:btih:...\nhttps://www.youtube.com/watch?v=..."}
            value={urls}
            onChange={(e) => {
              setUrls(e.target.value);
              setTorrentFile(null);
              setError(null);
            }}
            autoFocus
            spellCheck={false}
          />
          {torrentFile && (
            <div className="mt-1.5 flex items-center justify-between rounded-lg border border-[var(--border)] bg-[var(--panel)] px-2.5 py-1.5 text-[11px]">
              <span className="truncate text-muted">{torrentFile.name}</span>
              <button
                className="ml-2 shrink-0 text-subtle hover:text-[var(--text)]"
                onClick={() => setTorrentFile(null)}
                type="button"
              >
                Remove
              </button>
            </div>
          )}
          {error && (
            <div className="mt-1.5 rounded-lg border border-rose-400/25 bg-rose-500/10 px-2.5 py-1.5 text-[11px] text-rose-300">
              {error}
            </div>
          )}
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div>
            <label className="label">File name {multiple && <span className="normal-case text-subtle">(auto)</span>}</label>
            <input
              className="input"
              placeholder="Auto-detect from server"
              value={filename}
              disabled={multiple}
              onChange={(e) => setFilename(e.target.value)}
            />
          </div>
          <div>
            <label className="label">Save to</label>
            <div className="flex gap-1.5">
              <input
                className="input"
                value={directory}
                onChange={(e) => setDirectory(e.target.value)}
                placeholder="Default downloads folder"
              />
              <button className="btn shrink-0 px-2.5" onClick={() => void pickFolder()} type="button" title="Browse">
                <FolderOpen size={14} />
              </button>
            </div>
          </div>
          <div>
            <label className="label">Category</label>
            <select className="select" value={category} onChange={(e) => setCategory(e.target.value)}>
              <option value="Auto">Auto detect</option>
              {categoryNames.map((name) => (
                <option key={name} value={name}>
                  {name}
                </option>
              ))}
            </select>
          </div>
          <div>
            <label className="label">Priority</label>
            <select className="select" value={priority} onChange={(e) => setPriority(Number(e.target.value))}>
              <option value={0}>Low</option>
              <option value={5}>Normal</option>
              <option value={10}>High</option>
            </select>
          </div>
        </div>

        <div className="rounded-xl border border-[var(--border)] bg-[var(--panel)] p-3">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-1.5 text-[11px] font-medium text-muted">
              <Gauge size={13} /> Connections
            </div>
            <span className="rounded-md bg-[rgb(var(--accent)/0.14)] px-1.5 py-0.5 text-[11px] font-semibold accent-text tabular">
              {connections}
            </span>
          </div>
          <input
            type="range"
            min={1}
            max={32}
            value={connections}
            onChange={(e) => setConnections(clamp(Number(e.target.value), 1, 32))}
            className="mt-2 w-full"
          />
          <div className="mt-1 flex justify-between text-[9.5px] text-subtle">
            <span>1 — single stream</span>
            <span>More segments can be faster on supported servers</span>
            <span>32</span>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div>
            <label className="label">Speed limit (optional)</label>
            <div className="relative">
              <input
                className="input pr-12"
                placeholder="e.g. 5 MB/s"
                value={speedLimit}
                onChange={(e) => setSpeedLimit(e.target.value)}
              />
              <span className="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 text-[10px] text-subtle">
                per file
              </span>
            </div>
          </div>
          <label className="flex cursor-pointer items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--panel)] px-3 py-2">
            <div>
              <div className="text-[12px] font-medium text-[var(--text)]">Start immediately</div>
              <div className="text-[10px] text-subtle">Otherwise it waits in the queue</div>
            </div>
            <Toggle checked={startNow} onChange={setStartNow} />
          </label>
        </div>

        <button
          className="flex w-full items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--panel)] px-3 py-2 text-left"
          onClick={() => setAdvanced((v) => !v)}
          type="button"
        >
          <span className="flex items-center gap-1.5 text-[11.5px] font-medium text-muted">
            <Settings2 size={13} /> Authentication, headers &amp; verification
          </span>
          <ChevronDown size={14} className={`text-subtle transition-transform ${advanced ? "rotate-180" : ""}`} />
        </button>

        {advanced && (
          <div className="space-y-3 rounded-xl border border-[var(--border)] bg-[var(--panel)] p-3">
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div>
                <label className="label">Referer</label>
                <input className="input" placeholder="https://site.com/page" value={referer} onChange={(e) => setReferer(e.target.value)} />
              </div>
              <div>
                <label className="label">User agent</label>
                <input className="input" value={userAgent} onChange={(e) => setUserAgent(e.target.value)} placeholder="Default FDMX agent" />
              </div>
              <div>
                <label className="label">Username</label>
                <input className="input" value={username} onChange={(e) => setUsername(e.target.value)} autoComplete="off" />
              </div>
              <div>
                <label className="label">Password</label>
                <input className="input" type="password" value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="new-password" />
              </div>
            </div>
            <div>
              <label className="label">Cookies</label>
              <input className="input font-mono text-[10.5px]" placeholder="name=value; other=value" value={cookies} onChange={(e) => setCookies(e.target.value)} />
              <div className="mt-1 flex items-center gap-1 text-[9.5px] text-subtle">
                <ShieldCheck size={10} /> Credentials are encrypted with Windows DPAPI before being stored.
              </div>
            </div>
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div>
                <label className="label">Checksum algorithm</label>
                <select className="select" value={checksumAlgorithm} onChange={(e) => setChecksumAlgorithm(e.target.value)}>
                  <option value="">None</option>
                  <option value="md5">MD5</option>
                  <option value="sha1">SHA-1</option>
                  <option value="sha256">SHA-256</option>
                  <option value="sha512">SHA-512</option>
                </select>
              </div>
              <div>
                <label className="label">Expected checksum</label>
                <input
                  className="input font-mono text-[10.5px]"
                  placeholder="Paste hash"
                  value={checksumExpected}
                  disabled={!checksumAlgorithm}
                  onChange={(e) => setChecksumExpected(e.target.value)}
                />
              </div>
            </div>
          </div>
        )}

        <div className="flex items-start gap-2 rounded-xl border border-[rgb(var(--accent)/0.18)] bg-[rgb(var(--accent)/0.06)] px-3 py-2 text-[10.5px] leading-relaxed text-muted">
          <Sparkles size={13} className="mt-0.5 shrink-0 accent-text" />
          <span>
            Segmented transfers, automatic retry and resume are enabled by default. Servers without range
            support automatically fall back to a single stream.
          </span>
        </div>
      </div>
    </Modal>
  );
}


