import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, Plus, Square, X } from "lucide-react";
import { BrandWordmark } from "./Brand";
import { useApp } from "../lib/store";
import { api } from "../lib/api";
import { isTauri } from "../lib/tauri";

export function TitleBar() {
  const setAddOpen = useApp((s) => s.setAddOpen);
  const totalSpeed = useApp((s) => s.totalSpeed);
  const [maximized, setMaximized] = useState(false);
  const [registered, setRegistered] = useState<boolean | null>(null);

  useEffect(() => {
    if (!isTauri()) return;
    const win = getCurrentWindow();
    void win.isMaximized().then(setMaximized).catch(() => undefined);
    const unlistenPromise = win.onResized(() => {
      void win.isMaximized().then(setMaximized).catch(() => undefined);
    });
    return () => {
      void unlistenPromise.then((un) => un()).catch(() => undefined);
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    const check = () => {
      api
        .integrationStatus()
        .then((s) => !cancelled && setRegistered(s.registered))
        .catch(() => !cancelled && setRegistered(null));
    };
    check();
    const timer = setInterval(check, 30_000);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, []);

  const win = () => getCurrentWindow();

  return (
    <header className="titlebar-drag relative z-30 flex h-11 shrink-0 items-center gap-3 border-b border-[var(--border)] bg-[var(--bg)]/55 px-3 backdrop-blur-xl">
      <div className="no-drag md:hidden">
        <BrandWordmark compact />
      </div>
      <div className="flex items-center gap-1.5 pl-1 md:hidden">
        <span className="chip">
          <Copy size={11} className="accent-text" />
          {totalSpeed > 0 ? `${(totalSpeed / 1024 / 1024).toFixed(2)} MB/s` : "Idle"}
        </span>
      </div>

      <div className="hidden flex-1 items-center gap-2 md:flex">
        <span
          className={`inline-flex h-1.5 w-1.5 rounded-full ${
            registered === true
              ? "bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.9)]"
              : registered === false
                ? "bg-amber-400"
                : "bg-slate-500"
          }`}
        />
        <span className="text-[11px] font-medium text-subtle">
          {registered === true
            ? "Browser integration active"
            : registered === false
              ? "Browser integration not set up"
              : "Checking integration…"}
        </span>
        <span className="mx-2 h-3 w-px bg-[var(--border)]" />
        <span className="text-[11px] text-subtle">
          {totalSpeed > 0 ? "Transferring" : "Ready"} · local &amp; private
        </span>
      </div>

      <div className="no-drag ml-auto flex items-center gap-1">
        <button
          className="btn btn-primary h-7 gap-1.5 px-2.5 text-[11px]"
          onClick={() => setAddOpen(true)}
          title="New download (Ctrl+N)"
        >
          <Plus size={13} strokeWidth={2.5} />
          New download
        </button>
        <div className="mx-1 h-4 w-px bg-[var(--border)]" />
        <button
          className="icon-btn h-7 w-7"
          onClick={() => void win().minimize()}
          title="Minimize"
        >
          <Minus size={13} />
        </button>
        <button
          className="icon-btn h-7 w-7"
          onClick={() => {
            void win().toggleMaximize();
          }}
          title={maximized ? "Restore" : "Maximize"}
        >
          {maximized ? <Copy size={12} /> : <Square size={11} />}
        </button>
        <button
          className="icon-btn h-7 w-7 hover:!border-rose-400/30 hover:!bg-rose-500/15 hover:!text-rose-300"
          onClick={() => void win().close()}
          title="Close to tray"
        >
          <X size={13} />
        </button>
      </div>
    </header>
  );
}

