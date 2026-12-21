import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, MonitorSmartphone, Square, X } from "lucide-react";
import type { Notice } from "../lib/types";
import { errorText } from "../lib/api";

const isMac = typeof navigator !== "undefined" && /Mac/i.test(navigator.userAgent);

export function TitleBar({ notify }: { notify: Notice }) {
  const [maximized, setMaximized] = useState(false);
  useEffect(() => {
    if (!isTauri() || isMac) return;
    const current = getCurrentWindow();
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const update = () => void current.isMaximized().then(value => { if (!disposed) setMaximized(value); }).catch(() => undefined);
    update();
    void current.onResized(update).then(off => { if (disposed) off(); else unlisten = off; });
    return () => { disposed = true; unlisten?.(); };
  }, []);
  const control = (action: "minimize" | "toggleMaximize" | "close") => {
    if (isTauri()) void getCurrentWindow()[action]().catch(e => notify(errorText(e), "error"));
  };
  return <header className={`titlebar${isMac ? " macos" : ""}`}>
    <div className="titlebar-drag" data-tauri-drag-region onDoubleClick={isMac ? () => control("toggleMaximize") : undefined}>
      <MonitorSmartphone size={18} aria-hidden="true" data-tauri-drag-region />
      <span data-tauri-drag-region>MoConnect</span>
    </div>
    {!isMac && <div className="window-controls">
      <button type="button" aria-label="最小化" title="最小化" onClick={() => control("minimize")}><Minus size={16} /></button>
      <button type="button" aria-label={maximized ? "还原窗口" : "最大化"} title={maximized ? "还原窗口" : "最大化"} onClick={() => control("toggleMaximize")}>{maximized ? <Copy size={13} /> : <Square size={13} />}</button>
      <button type="button" className="window-close" aria-label="关闭窗口" title="关闭窗口" onClick={() => control("close")}><X size={18} /></button>
    </div>}
  </header>;
}