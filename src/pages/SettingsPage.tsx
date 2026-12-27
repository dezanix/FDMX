import { useEffect, useMemo, useState } from "react";
import {
  Bell,
  Check,
  Copy,
  Download,
  Film,
  FolderTree,
  Globe,
  HardDrive,
  Info,
  Loader2,
  Monitor,
  Moon,
  Network,
  Palette,
  Pencil,
  Plus,
  RefreshCw,
  Rocket,
  RotateCcw,
  Save,
  ShieldCheck,
  Sun,
  Terminal,
  Trash2,
  Upload,
} from "lucide-react";
import { useShallow } from "zustand/react/shallow";
import { api } from "../lib/api";
import { applyTheme, useApp } from "../lib/store";
import type { Category, IntegrationStatus, Settings, UpdateInfo } from "../lib/types";
import { bytes } from "../lib/format";
import { Modal, PageHeader, Segmented, Toggle } from "../components/UI";

const ACCENTS = ["#9becce", "#6fd6ba", "#8cc8f4", "#f2c879", "#f09a8e", "#b7a6f5", "#8dd3a8", "#e6a8c7"];

export function SettingsPage() {
  const { settings, setSettings, info, tools, refreshTools, toast, refreshCategories, categories } = useApp(
    useShallow((s) => ({
      settings: s.settings,
      setSettings: s.setSettings,
      info: s.info,
      tools: s.tools,
      refreshTools: s.refreshTools,
      toast: s.toast,
      refreshCategories: s.refreshCategories,
      categories: s.categories,
    })),
  );
  const [draft, setDraft] = useState<Settings | null>(settings);
  const [saving, setSaving] = useState(false);
  const [integration, setIntegration] = useState<IntegrationStatus | null>(null);
  const [registering, setRegistering] = useState(false);
  const [checkingTools, setCheckingTools] = useState(false);
  const [copiedTool, setCopiedTool] = useState<string | null>(null);
  const [catModal, setCatModal] = useState<{ id: string; name: string; extensions: string; directory: string; builtin: boolean } | null>(null);
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [downloadingUpdate, setDownloadingUpdate] = useState(false);

  useEffect(() => {
    setDraft(settings);
  }, [settings]);

  useEffect(() => {
    api.integrationStatus().then(setIntegration).catch(() => undefined);
  }, []);

  const ffmpegReady = !!tools?.ffmpeg.available;
  const toolRows = tools ? [tools.ffmpeg, tools.ytDlp] : [];

  const checkTools = async () => {
    setCheckingTools(true);
    try {
      const next = await refreshTools();
      if (next.allAvailable) {
        toast("Media tools ready", "FFmpeg and yt-dlp were detected.", "success");
      } else {
        toast("Some tools are still missing", "Run the missing PowerShell command, then check again.", "info");
      }
    } catch {
      // the store already reports the failure
    } finally {
      setCheckingTools(false);
    }
  };

  const copyInstallCommand = async (name: string, command: string) => {
    try {
      await navigator.clipboard.writeText(command);
      setCopiedTool(name);
      toast("Install command copied", "Paste it into PowerShell and press Enter.", "success");
      setTimeout(() => setCopiedTool((current) => (current === name ? null : current)), 2000);
    } catch {
      toast("Clipboard unavailable", "Select the command text and copy it manually.", "error");
    }
  };

  const dirty = useMemo(
    () => !!draft && !!settings && JSON.stringify(draft) !== JSON.stringify(settings),
    [draft, settings],
  );

  const set = <K extends keyof Settings>(key: K, value: Settings[K]) => {
    setDraft((d) => {
      if (!d) return d;
      const next = { ...d, [key]: value };
      if (key === "theme" || key === "accent") applyTheme(next);
      return next;
    });
  };

  const setNotification = (key: keyof Settings["notifications"], value: boolean) => {
    setDraft((d) =>
      d ? { ...d, notifications: { ...d.notifications, [key]: value } } : d,
    );
  };

  const save = async () => {
    if (!draft) return;
    setSaving(true);
    try {
      const saved = await api.saveSettings(draft);
      setSettings(saved);
      setDraft(saved);
      toast("Settings saved", "Changes applied immediately.", "success");
    } catch (e) {
      toast("Could not save settings", String(e), "error");
    } finally {
      setSaving(false);
    }
  };

  const reset = () => {
    setDraft(settings);
    if (settings) applyTheme(settings);
  };

  const register = async () => {
    setRegistering(true);
    try {
      const status = await api.registerBrowserIntegration();
      setIntegration(status);
      toast(
        status.registered ? "Browser integration installed" : "Registration incomplete",
        status.registered
          ? "Native messaging host registered for supported browsers."
          : "Close your browsers and try again, or register manually from docs.",
        status.registered ? "success" : "error",
      );
    } catch (e) {
      toast("Registration failed", String(e), "error");
    } finally {
      setRegistering(false);
    }
  };

  const unregister = async () => {
    setRegistering(true);
    try {
      const status = await api.unregisterBrowserIntegration();
      setIntegration(status);
      toast("Browser integration removed", undefined, "success");
    } catch (e) {
      toast("Could not unregister", String(e), "error");
    } finally {
      setRegistering(false);
    }
  };

  const pickFolder = async () => {
    try {
      const dir = await api.pickDirectory();
      if (dir) set("downloadDir", dir);
    } catch (e) {
      toast("Could not open folder picker", String(e), "error");
    }
  };

  const saveCategory = async () => {
    if (!catModal) return;
    if (!catModal.name.trim()) {
      toast("Category needs a name", undefined, "error");
      return;
    }
    const cat: Category = {
      id: catModal.id || crypto.randomUUID(),
      name: catModal.name.trim(),
      extensions: catModal.extensions
        .split(",")
        .map((e) => e.trim().replace(/^\./, "").toLowerCase())
        .filter(Boolean),
      directory: catModal.directory.trim() || null,
      builtin: catModal.builtin,
    };
    try {
      await api.saveCategory(cat);
      await refreshCategories();
      setCatModal(null);
      toast("Category saved", cat.name, "success");
    } catch (e) {
      toast("Could not save category", String(e), "error");
    }
  };

  const deleteCategory = async (cat: Category) => {
    if (!window.confirm(`Delete category “${cat.name}”? Existing downloads keep their category label.`)) return;
    try {
      await api.deleteCategory(cat.id);
      await refreshCategories();
      toast("Category deleted", undefined, "success");
    } catch (e) {
      toast("Could not delete category", String(e), "error");
    }
  };

  const checkUpdate = async (silent = false) => {
    setCheckingUpdate(true);
    try {
      const info = await api.checkUpdate();
      setUpdateInfo(info);
      if (!silent) {
        toast(
          info.available ? `FDMX ${info.latest} is available` : "You are up to date",
          info.available ? "A newer GitHub release is ready to download." : `Latest release: ${info.latest}`,
          info.available ? "info" : "success",
        );
      }
    } catch (e) {
      if (!silent) toast("Update check failed", String(e), "error");
    } finally {
      setCheckingUpdate(false);
    }
  };

  const installUpdate = async () => {
    if (!updateInfo?.assetUrl || !updateInfo.checksumUrl) return;
    setDownloadingUpdate(true);
    try {
      const path = await api.downloadUpdate(updateInfo);
      toast("Update downloaded", "Opening the verified installer…", "success");
      await api.openPath(path);
    } catch (e) {
      toast("Could not download update", String(e), "error");
    } finally {
      setDownloadingUpdate(false);
    }
  };

  if (!draft) {
    return (
      <div className="space-y-3">
        <div className="skeleton h-10 w-64" />
        <div className="skeleton h-[300px] w-full" />
      </div>
    );
  }

  return (
    <div className="space-y-4 pb-16">
      <PageHeader
        eyebrow="Preferences"
        title="Settings"
        description="Tune the engine, appearance, integrations and behaviour. Everything is stored locally."
        actions={
          <>
            <button className="btn btn-ghost" onClick={reset} disabled={!dirty}>
              <RotateCcw size={13} /> Reset
            </button>
            <button className="btn btn-primary" onClick={() => void save()} disabled={!dirty || saving}>
              {saving ? <Loader2 size={14} className="animate-spin" /> : <Save size={14} />}
              Save changes
            </button>
          </>
        }
      />

      <Section icon={<Palette size={15} />} title="Appearance" description="Theme and accent color for the whole app.">
        <div className="space-y-4">
          <div>
            <label className="label">Theme</label>
            <Segmented
              value={draft.theme as "dark" | "light" | "system"}
              onChange={(v) => set("theme", v)}
              options={[
                { value: "light", label: "Light" },
                { value: "dark", label: "Dark" },
                { value: "system", label: "System" },
              ]}
            />
            <div className="mt-2 flex items-center gap-2 text-[10.5px] text-subtle">
              {draft.theme === "system" ? <Monitor size={12} /> : draft.theme === "dark" ? <Moon size={12} /> : <Sun size={12} />}
              {draft.theme === "system" ? "Follows Windows appearance" : draft.theme === "dark" ? "Always dark" : "Always light"}
            </div>
          </div>
          <div>
            <label className="label">Accent color</label>
            <div className="flex flex-wrap items-center gap-2">
              {ACCENTS.map((c) => (
                <button
                  key={c}
                  onClick={() => set("accent", c)}
                  className={`h-7 w-7 rounded-full border-2 transition-transform hover:scale-110 ${
                    draft.accent.toLowerCase() === c ? "border-[var(--primary-strong)]" : "border-transparent"
                  }`}
                  style={{ background: c }}
                  title={c}
                >
                  {draft.accent.toLowerCase() === c && <Check size={13} className="mx-auto text-primary-ink" />}
                </button>
              ))}
              <label className="ml-1 flex cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--input-bg)] px-2 py-1 text-[10.5px] text-muted">
                <input
                  type="color"
                  value={draft.accent}
                  onChange={(e) => set("accent", e.target.value)}
                  className="h-4 w-5 cursor-pointer border-0 bg-transparent p-0"
                />
                Custom
              </label>
              <span className="text-[10px] font-mono text-subtle">{draft.accent}</span>
            </div>
          </div>
        </div>
      </Section>

      <Section icon={<Download size={15} />} title="Downloads" description="Defaults applied to new transfers.">
        <div className="space-y-4">
          <div>
            <label className="label">Default download folder</label>
            <div className="flex gap-1.5">
              <input className="input" value={draft.downloadDir} onChange={(e) => set("downloadDir", e.target.value)} />
              <button className="btn shrink-0 px-2.5" onClick={() => void pickFolder()}>
                <FolderTree size={14} />
              </button>
            </div>
            <div className="mt-1 text-[10px] text-subtle">
              {info ? `${bytes(info.freeSpace)} free on this drive` : "Local folder"}
            </div>
            <div className="mt-2.5 flex items-start gap-2 rounded-xl border border-primary-border bg-primary-soft px-3 py-2 text-[10.5px] leading-relaxed text-muted">
              <ShieldCheck size={12} className="mt-0.5 shrink-0 text-primary-strong" />
              <span>All new downloads save here automatically. FDMX never asks for a folder before each download.</span>
            </div>
          </div>

          <SwitchRow
            title="Ask for video quality"
            desc="Show resolution and audio-only choices before downloading videos from supported sites."
            checked={draft.askVideoQuality}
            onChange={(v) => set("askVideoQuality", v)}
          />
          <SwitchRow
            title="Monitor clipboard for links"
            desc="Show a quick prompt when you copy an http(s) download link while FDMX is focused."
            checked={draft.clipboardMonitor}
            onChange={(v) => set("clipboardMonitor", v)}
          />

          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <Slider
              label="Simultaneous downloads"
              hint="Files downloading at the same time"
              value={draft.simultaneousDownloads}
              min={1}
              max={16}
              onChange={(v) => set("simultaneousDownloads", v)}
            />
            <Slider
              label="Connections per file"
              hint="Parallel segments for range-enabled servers"
              value={draft.maxConnections}
              min={1}
              max={32}
              onChange={(v) => set("maxConnections", v)}
            />
            <Slider
              label="Retry attempts"
              hint="Exponential backoff between retries"
              value={draft.maxRetries}
              min={0}
              max={20}
              onChange={(v) => set("maxRetries", v)}
            />
            <div>
              <label className="label">Default priority</label>
              <select
                className="select"
                value={draft.defaultPriority}
                onChange={(e) => set("defaultPriority", Number(e.target.value))}
              >
                <option value={0}>Low</option>
                <option value={5}>Normal</option>
                <option value={10}>High</option>
              </select>
            </div>
          </div>

          <SwitchRow
            title="Automatic categorization"
            desc="Sort downloads into Videos, Music, Documents and more by extension."
            checked={draft.autoCategorize}
            onChange={(v) => set("autoCategorize", v)}
          />
          <SwitchRow
            title="Resume unfinished downloads on launch"
            desc="Continue interrupted transfers automatically when FDMX starts."
            checked={draft.resumeOnStart}
            onChange={(v) => set("resumeOnStart", v)}
          />
        </div>
      </Section>

      <Section icon={<Network size={15} />} title="Network" description="Bandwidth, proxy and request identity.">
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <div>
            <label className="label">Global speed limit</label>
            <div className="relative">
              <input
                className="input pr-12"
                type="number"
                min={0}
                step={0.5}
                value={draft.globalSpeedLimit ? +(draft.globalSpeedLimit / 1024 / 1024).toFixed(2) : 0}
                onChange={(e) => set("globalSpeedLimit", Math.max(0, Number(e.target.value)) * 1024 * 1024)}
              />
              <span className="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 text-[10px] text-subtle">MB/s · 0 = off</span>
            </div>
          </div>
          <div>
            <label className="label">Per-download limit</label>
            <div className="relative">
              <input
                className="input pr-12"
                type="number"
                min={0}
                step={0.5}
                value={draft.perDownloadLimit ? +(draft.perDownloadLimit / 1024 / 1024).toFixed(2) : 0}
                onChange={(e) => set("perDownloadLimit", Math.max(0, Number(e.target.value)) * 1024 * 1024)}
              />
              <span className="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 text-[10px] text-subtle">MB/s · 0 = off</span>
            </div>
          </div>
          <div>
            <label className="label">Connection timeout</label>
            <div className="relative">
              <input
                className="input pr-12"
                type="number"
                min={5}
                max={300}
                value={draft.connectionTimeoutSecs}
                onChange={(e) => set("connectionTimeoutSecs", Number(e.target.value))}
              />
              <span className="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 text-[10px] text-subtle">seconds</span>
            </div>
          </div>
          <div>
            <label className="label">Proxy</label>
            <input
              className="input"
              placeholder="http://host:port or socks5://host:port"
              value={draft.proxy}
              onChange={(e) => set("proxy", e.target.value)}
            />
          </div>
          <div className="sm:col-span-2">
            <label className="label">User agent</label>
            <input className="input font-mono text-[10.5px]" value={draft.userAgent} onChange={(e) => set("userAgent", e.target.value)} />
          </div>
        </div>
      </Section>

      <Section icon={<Upload size={15} />} title="Torrent" description="BitTorrent listening, seeding and peer behaviour.">
        <div className="space-y-3">
          <SwitchRow
            title="Seed after download completes"
            desc="Keep sharing finished torrents until the upload ratio target is reached."
            checked={draft.torrentSeedAfterComplete}
            onChange={(v) => set("torrentSeedAfterComplete", v)}
          />
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
            <div>
              <label className="label">Seed ratio target</label>
              <input
                className="input"
                type="number"
                min={0}
                max={100}
                step={0.1}
                disabled={!draft.torrentSeedAfterComplete}
                value={draft.torrentSeedRatio}
                onChange={(e) => set("torrentSeedRatio", Math.max(0, Number(e.target.value)))}
              />
            </div>
            <div>
              <label className="label">Listening port</label>
              <input
                className="input"
                type="number"
                min={0}
                max={65535}
                value={draft.torrentPort}
                onChange={(e) => set("torrentPort", Math.max(0, Number(e.target.value)))}
              />
              <div className="mt-1 text-[9.5px] text-subtle">0 = automatic</div>
            </div>
            <div>
              <label className="label">Peer limit</label>
              <input
                className="input"
                type="number"
                min={1}
                max={200}
                value={draft.torrentPeerLimit}
                onChange={(e) => set("torrentPeerLimit", Math.max(1, Number(e.target.value)))}
              />
            </div>
          </div>
          <SwitchRow
            title="UPnP port forwarding"
            desc="Ask your router to forward the torrent listening port automatically."
            checked={draft.torrentUpnp}
            onChange={(v) => set("torrentUpnp", v)}
          />
        </div>
      </Section>

      <Section icon={<Film size={15} />} title="Media" description="Stream detection and runtime-detected FFmpeg and yt-dlp tools.">
        <div className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="text-[10.5px] leading-relaxed text-subtle">
              FDMX does not bundle media tools. Install missing tools in PowerShell and re-detect without restarting.
            </div>
            <button className="btn h-7 px-2.5 text-[10.5px]" onClick={() => void checkTools()} disabled={checkingTools}>
              {checkingTools ? <Loader2 size={12} className="animate-spin" /> : <RefreshCw size={12} />}
              Re-detect tools
            </button>
          </div>
          {toolRows.map((tool) => (
            <div key={tool.name} className="rounded-xl border border-[var(--border)] bg-[var(--surface-deep)]">
              <div className="flex items-center justify-between gap-3 p-3">
                <div className="flex min-w-0 items-center gap-2.5">
                  <div className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-lg ${tool.available ? "bg-success-soft text-success" : "bg-warning-soft text-warning"}`}>
                    {tool.available ? <Check size={15} /> : <Info size={15} />}
                  </div>
                  <div className="min-w-0">
                    <div className="text-[12px] font-medium text-[var(--text)]">
                      {tool.name} {tool.available ? "detected" : "not installed"}
                    </div>
                    <div className="max-w-[480px] truncate text-[10px] text-subtle">
                      {tool.available
                        ? `${tool.version ?? "available"} · ${tool.path ?? ""}`
                        : tool.name === "FFmpeg"
                          ? "Needed for merging video and audio, remuxing and converting media."
                          : "Needed for downloading videos from supported pages such as YouTube and Vimeo."}
                    </div>
                  </div>
                </div>
                <span className={`chip shrink-0 ${tool.available ? "border-success-border bg-success-soft text-success" : "border-warning-border bg-warning-soft text-warning"}`}>
                  {tool.available ? "ready" : "missing"}
                </span>
              </div>
              {!tool.available && (
                <div className="flex items-start gap-2 border-t border-[var(--border)] p-2.5">
                  <Terminal size={13} className="mt-0.5 shrink-0 text-subtle" />
                  <code className="min-w-0 flex-1 select-all whitespace-pre-wrap break-all font-mono text-[10px] leading-relaxed text-muted">
                    {tool.installCommand}
                  </code>
                  <button
                    className="btn h-7 shrink-0 px-2 text-[10px]"
                    onClick={() => void copyInstallCommand(tool.name, tool.installCommand)}
                    aria-label={`Copy ${tool.name} install command`}
                  >
                    {copiedTool === tool.name ? <Check size={12} className="text-success" /> : <Copy size={12} />}
                    {copiedTool === tool.name ? "Copied" : "Copy"}
                  </button>
                </div>
              )}
            </div>
          ))}
          <SwitchRow
            title="Auto-remux streamed media"
            desc="Convert downloaded .ts streams to .mp4 after completion when FFmpeg is available."
            checked={draft.autoRemux}
            onChange={(v) => set("autoRemux", v)}
            disabled={!ffmpegReady}
          />
          <SwitchRow
            title="Detect media in browsers"
            desc="Let the extension surface HLS, DASH and direct media links for quality selection."
            checked={draft.mediaDetection}
            onChange={(v) => set("mediaDetection", v)}
          />
          <SwitchRow
            title="Browser context menu"
            desc="Show “Download with FDMX” when right-clicking links and media."
            checked={draft.contextMenu}
            onChange={(v) => set("contextMenu", v)}
          />
        </div>
      </Section>

      <Section
        icon={<Globe size={15} />}
        title="Browser integration"
        description="Native messaging host for Chrome, Edge, Brave, Vivaldi, Opera, Firefox and LibreWolf."
      >
        <div className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[var(--border)] bg-[var(--surface-deep)] p-3">
            <div className="flex items-center gap-2.5">
              <div className={`flex h-9 w-9 items-center justify-center rounded-xl ${integration?.registered ? "bg-success-soft text-success" : "bg-[var(--surface-deep)] text-muted"}`}>
                <ShieldCheck size={16} />
              </div>
              <div>
                <div className="text-[12px] font-semibold text-[var(--text)]">
                  {integration?.registered ? "Native host registered" : "Not registered"}
                </div>
                <div className="text-[10px] text-subtle">
                  Host manifest name <span className="font-mono">com.fdmx.host</span>
                  {integration?.extensionId && (
                    <> · extension <span className="font-mono">{integration.extensionId.slice(0, 12)}…</span></>
                  )}
                </div>
              </div>
            </div>
            <div className="flex items-center gap-1.5">
              <button className="btn btn-primary h-7 px-2.5 text-[10.5px]" onClick={() => void register()} disabled={registering}>
                {registering ? <Loader2 size={12} className="animate-spin" /> : <ShieldCheck size={12} />}
                {integration?.registered ? "Re-register" : "Register integration"}
              </button>
              {integration?.registered && (
                <button className="btn h-7 px-2.5 text-[10.5px]" onClick={() => void unregister()} disabled={registering}>
                  Remove
                </button>
              )}
            </div>
          </div>

          <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
            {(integration?.browsers ?? []).map((b) => (
              <div key={b.id} className="flex items-center justify-between rounded-lg border border-[var(--border)] bg-[var(--surface-deep)] px-2.5 py-1.5">
                <span className="text-[11px] text-muted">{b.browser}</span>
                <span className={`text-[9.5px] font-medium ${b.nativeHostRegistered ? "text-success" : b.enabled ? "text-warning" : "text-subtle"}`}>
                  {b.nativeHostRegistered ? "registered" : b.enabled ? "detected" : "not found"}
                </span>
              </div>
            ))}
            {!integration && (
              <div className="text-[10.5px] text-subtle">Loading browser status…</div>
            )}
          </div>

          <div className="rounded-xl border border-[var(--border)] bg-[var(--surface-deep)] p-3 text-[10.5px] leading-relaxed text-subtle">
            <div className="mb-1 flex items-center gap-1.5 font-medium text-muted">
              <Info size={12} /> Setup
            </div>
            Register the host here, then load the unpacked extension from the <span className="font-mono">extension/</span>{" "}
            folder (chrome://extensions → Developer mode → Load unpacked). The extension uses extension ID{" "}
            <span className="font-mono">{integration?.extensionId ?? "lkedaokdnhegebgmpfedkocejfppiffm"}</span>. Run{" "}
            <span className="font-mono">npm run ext:build</span> to produce store-ready packages.
          </div>
        </div>
      </Section>

      <Section icon={<Bell size={15} />} title="Notifications" description="System notifications for important events.">
        <div className="space-y-2.5">
          <SwitchRow
            title="Enable notifications"
            desc="Show native Windows notifications from FDMX."
            checked={draft.notifications.enabled}
            onChange={(v) => setNotification("enabled", v)}
          />
          <div className={`grid grid-cols-1 gap-2 pl-1 transition-opacity sm:grid-cols-2 ${draft.notifications.enabled ? "" : "pointer-events-none opacity-40"}`}>
            {[
              ["onStarted", "Download started"],
              ["onCompleted", "Download completed"],
              ["onFailed", "Download failed"],
              ["onScheduled", "Scheduled actions"],
            ].map(([key, label]) => (
              <label key={key} className="flex items-center justify-between rounded-lg border border-[var(--border)] bg-[var(--surface-deep)] px-2.5 py-1.5">
                <span className="text-[11px] text-muted">{label}</span>
                <Toggle
                  checked={draft.notifications[key as keyof Settings["notifications"]] as boolean}
                  onChange={(v) => setNotification(key as keyof Settings["notifications"], v)}
                  disabled={!draft.notifications.enabled}
                />
              </label>
            ))}
            <label className="flex items-center justify-between rounded-lg border border-[var(--border)] bg-[var(--surface-deep)] px-2.5 py-1.5">
              <span className="text-[11px] text-muted">Play sound</span>
              <Toggle
                checked={draft.notifications.sound}
                onChange={(v) => setNotification("sound", v)}
                disabled={!draft.notifications.enabled}
              />
            </label>
          </div>
        </div>
      </Section>

      <Section icon={<Rocket size={15} />} title="Startup & behaviour" description="How FDMX behaves when you launch or close it.">
        <div className="space-y-2.5">
          <SwitchRow
            title="Launch on startup"
            desc="Start FDMX with Windows minimized to the tray and keep the queue moving."
            checked={draft.launchOnStartup}
            onChange={(v) => set("launchOnStartup", v)}
          />
          <SwitchRow
            title="Minimize to tray"
            desc="Keep FDMX running in the notification area when the window closes."
            checked={draft.minimizeToTray}
            onChange={(v) => set("minimizeToTray", v)}
          />
          <SwitchRow
            title="Show speed in tray"
            desc="Display live throughput next to the tray icon."
            checked={draft.traySpeed}
            onChange={(v) => set("traySpeed", v)}
          />
          <SwitchRow
            title="Floating download button"
            desc="Show a compact always-available button when the extension detects media."
            checked={draft.floatingButton}
            onChange={(v) => set("floatingButton", v)}
          />
          <SwitchRow
            title="Confirm before exit"
            desc="Warn when closing with active transfers."
            checked={draft.confirmOnExit}
            onChange={(v) => set("confirmOnExit", v)}
          />
          <SwitchRow
            title="Download diagnostics"
            desc="Opt in to sanitized request and response logs for troubleshooting. Cookies, authorization headers and POST bodies are never recorded."
            checked={draft.diagnostics}
            onChange={(v) => set("diagnostics", v)}
          />
          <div className="flex items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--surface-deep)] px-3 py-2">
            <div>
              <div className="text-[12px] font-medium text-[var(--text)]">On manual launch</div>
              <div className="text-[10px] text-subtle">Open the dashboard or stay in the tray. Startup launches always stay in the tray.</div>
            </div>
            <select
              className="select !w-auto text-[11px]"
              value={draft.startupBehavior}
              onChange={(e) => set("startupBehavior", e.target.value)}
            >
              <option value="dashboard">Show dashboard</option>
              <option value="tray">Start in tray</option>
            </select>
          </div>
        </div>
      </Section>

      <Section
        icon={<RefreshCw size={15} />}
        title="Updates"
        description="Check GitHub Releases and install a checksum-verified update."
      >
        <div className="space-y-3">
          <SwitchRow
            title="Check for updates on launch"
            desc="Ask GitHub once per launch whether a newer FDMX release exists."
            checked={draft.autoUpdateCheck}
            onChange={(v) => set("autoUpdateCheck", v)}
          />
          <div className="rounded-xl border border-[var(--border)] bg-[var(--surface-deep)] p-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <div className="text-[12px] font-medium text-[var(--text)]">Installed version</div>
                <div className="mt-0.5 text-[10px] text-subtle">
                  FDMX v{info?.version ?? "—"}
                  {updateInfo && (
                    <> · latest release {updateInfo.available ? `v${updateInfo.latest} available` : "is already installed"}</>
                  )}
                </div>
              </div>
              <div className="flex items-center gap-1.5">
                {updateInfo?.available && updateInfo.assetUrl && updateInfo.checksumUrl && (
                  <button
                    className="btn btn-primary h-7 px-2.5 text-[10.5px]"
                    onClick={() => void installUpdate()}
                    disabled={downloadingUpdate}
                  >
                    {downloadingUpdate ? <Loader2 size={12} className="animate-spin" /> : <Download size={12} />}
                    Download v{updateInfo.latest}
                  </button>
                )}
                <button
                  className="btn h-7 px-2.5 text-[10.5px]"
                  onClick={() => void checkUpdate()}
                  disabled={checkingUpdate}
                >
                  {checkingUpdate ? <Loader2 size={12} className="animate-spin" /> : <RefreshCw size={12} />}
                  Check now
                </button>
              </div>
            </div>
            {updateInfo?.available && updateInfo.notes && (
              <pre className="mt-2.5 max-h-32 overflow-y-auto whitespace-pre-wrap rounded-lg border border-[var(--border)] bg-[var(--surface)] p-2.5 font-sans text-[10px] leading-relaxed text-muted">
                {updateInfo.notes.slice(0, 1200)}
              </pre>
            )}
          </div>
          <div className="text-[10px] leading-relaxed text-subtle">
            Updates are downloaded from <span className="font-mono">github.com/dezanix/FDMX/releases</span> and verified
            against the release&apos;s SHA-256 checksum before the installer opens.
          </div>
        </div>
      </Section>

      <Section
        icon={<FolderTree size={15} />}
        title="Categories"
        description="File-type routing rules. Custom categories stay active without cluttering navigation."
        action={
          <button
            className="btn h-7 px-2.5 text-[10.5px]"
            onClick={() => setCatModal({ id: "", name: "", extensions: "", directory: "", builtin: false })}
          >
            <Plus size={12} /> Add category
          </button>
        }
      >
        <div className="overflow-hidden rounded-xl border border-[var(--border)]">
          <div className="grid grid-cols-[1fr_1.4fr_90px] gap-2 border-b border-[var(--border)] bg-[var(--surface-deep)] px-3 py-1.5 text-[9.5px] font-semibold uppercase tracking-[0.12em] text-subtle">
            <span>Category</span>
            <span>Extensions</span>
            <span className="text-right">Actions</span>
          </div>
          {categories.map((c) => (
            <div key={c.id} className="grid grid-cols-[1fr_1.4fr_90px] items-center gap-2 border-b border-[var(--border)] px-3 py-2 last:border-0">
              <div className="flex items-center gap-1.5">
                <span className="truncate text-[11.5px] text-[var(--text)]">{c.name}</span>
                {c.builtin && <span className="chip px-1 py-0 text-[8.5px]">built-in</span>}
              </div>
              <div className="truncate font-mono text-[10px] text-subtle" title={c.extensions.join(", ")}>
                {c.extensions.length ? c.extensions.map((e) => `.${e}`).join(", ") : "—"}
              </div>
              <div className="flex items-center justify-end gap-0.5">
                <button
                  className="icon-btn h-6 w-6"
                  onClick={() =>
                    setCatModal({
                      id: c.id,
                      name: c.name,
                      extensions: c.extensions.join(", "),
                      directory: c.directory ?? "",
                      builtin: c.builtin,
                    })
                  }
                  title="Edit"
                >
                  <Pencil size={11} />
                </button>
                {!c.builtin && (
                  <button
                    className="icon-btn danger-hover h-6 w-6"
                    onClick={() => void deleteCategory(c)}
                    title="Delete"
                  >
                    <Trash2 size={11} />
                  </button>
                )}
              </div>
            </div>
          ))}
        </div>
      </Section>

      <div className="flex items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--surface-deep)] px-4 py-3">
        <div className="flex items-center gap-2 text-[10.5px] text-subtle">
          <Monitor size={13} />
          FDMX v{info?.version ?? "1.0.0"} · SQLite WAL · local-only engine
          <Sun size={12} className="ml-2" />
        </div>
        <span className="font-display text-[10px] font-semibold uppercase tracking-[0.18em] accent-text">
          Developed by MH Fahim
        </span>
      </div>

      {dirty && (
        <div className="settings-save-bar panel-strong fixed bottom-4 left-[252px] right-4 z-30 flex items-center justify-between rounded-2xl px-4 py-3">
          <div className="flex items-center gap-2 text-[11.5px] text-muted">
            <span className="h-1.5 w-1.5 rounded-full bg-warning" /> You have unsaved changes
          </div>
          <div className="flex items-center gap-2">
            <button className="btn btn-ghost h-7 px-2.5 text-[10.5px]" onClick={reset}>
              Discard
            </button>
            <button className="btn btn-primary h-7 px-3 text-[10.5px]" onClick={() => void save()} disabled={saving}>
              {saving ? <Loader2 size={12} className="animate-spin" /> : <Save size={12} />} Save
            </button>
          </div>
        </div>
      )}

      <Modal
        open={!!catModal}
        onClose={() => setCatModal(null)}
        title={catModal?.id ? "Edit category" : "New category"}
        subtitle="Map file extensions to a destination folder."
        icon={<FolderTree size={16} />}
        width="max-w-md"
        footer={
          <>
            <button className="btn btn-ghost" onClick={() => setCatModal(null)}>
              Cancel
            </button>
            <button className="btn btn-primary" onClick={() => void saveCategory()}>
              Save category
            </button>
          </>
        }
      >
        {catModal && (
          <div className="space-y-3">
            <div>
              <label className="label">Name</label>
              <input
                className="input"
                value={catModal.name}
                onChange={(e) => setCatModal({ ...catModal, name: e.target.value })}
                placeholder="e.g. ebooks"
                autoFocus
              />
            </div>
            <div>
              <label className="label">Extensions (comma separated)</label>
              <input
                className="input font-mono text-[11px]"
                value={catModal.extensions}
                onChange={(e) => setCatModal({ ...catModal, extensions: e.target.value })}
                placeholder="epub, mobi, azw3"
              />
            </div>
            <div>
              <label className="label">Custom folder (optional)</label>
              <div className="flex gap-1.5">
                <input
                  className="input"
                  value={catModal.directory}
                  onChange={(e) => setCatModal({ ...catModal, directory: e.target.value })}
                  placeholder="Leave empty to use the default folder"
                />
                <button
                  className="btn shrink-0 px-2.5"
                  onClick={async () => {
                    const dir = await api.pickDirectory().catch(() => "");
                    if (dir) setCatModal({ ...catModal, directory: dir });
                  }}
                >
                  <FolderTree size={13} />
                </button>
              </div>
            </div>
            <div className="flex items-start gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--surface-deep)] px-2.5 py-2 text-[10px] text-subtle">
              <HardDrive size={11} className="mt-0.5 shrink-0" />
              Extensions are matched at add time when automatic categorization is enabled.
            </div>
          </div>
        )}
      </Modal>
    </div>
  );
}

function Section({
  icon,
  title,
  description,
  action,
  children,
}: {
  icon: React.ReactNode;
  title: string;
  description?: string;
  action?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <section className="panel overflow-hidden">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] px-5 py-3.5">
        <div className="flex items-center gap-2.5">
          <div className="flex h-8 w-8 items-center justify-center rounded-xl border border-primary-border bg-primary-soft text-primary-strong">
            {icon}
          </div>
          <div>
            <h2 className="text-[12.5px] font-semibold text-[var(--text)]">{title}</h2>
            {description && <p className="text-[10px] text-subtle">{description}</p>}
          </div>
        </div>
        {action}
      </div>
      <div className="px-5 py-4">{children}</div>
    </section>
  );
}

function SwitchRow({
  title,
  desc,
  checked,
  onChange,
  disabled,
}: {
  title: string;
  desc: string;
  checked: boolean;
  onChange: (v: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <div className={`flex items-center justify-between rounded-2xl border border-[var(--border)] bg-[var(--surface-deep)] px-3.5 py-3 ${disabled ? "opacity-50" : ""}`}>
      <div className="min-w-0 pr-4">
        <div className="text-[12px] font-medium text-[var(--text)]">{title}</div>
        <div className="mt-0.5 text-[10px] leading-snug text-subtle">{desc}</div>
      </div>
      <Toggle checked={checked} onChange={onChange} disabled={disabled} />
    </div>
  );
}

function Slider({
  label,
  hint,
  value,
  min,
  max,
  onChange,
}: {
  label: string;
  hint: string;
  value: number;
  min: number;
  max: number;
  onChange: (v: number) => void;
}) {
  return (
    <div>
      <div className="flex items-center justify-between">
        <label className="label mb-0">{label}</label>
        <span className="rounded-md bg-primary-soft px-1.5 py-0.5 text-[10.5px] font-semibold text-primary-strong tabular">
          {value}
        </span>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        className="mt-2 w-full"
      />
      <div className="mt-0.5 flex justify-between text-[9px] text-subtle">
        <span>{hint}</span>
        <span>
          {min}–{max}
        </span>
      </div>
    </div>
  );
}

