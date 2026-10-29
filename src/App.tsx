import { useCallback, useEffect, useRef, useState } from "react";
import { Activity, CircleCheck, CircleAlert, ListFilter, MonitorSmartphone, Settings2, SlidersHorizontal, Smartphone, X } from "lucide-react";
import { useBackend } from "./lib/api";
import { activeSession, type Notice } from "./lib/types";
import { Button } from "./components/ui";
import { Devices } from "./pages/Devices";
import { Profiles } from "./pages/Profiles";
import { Sessions, Logs } from "./pages/Activity";
import { Settings } from "./pages/Settings";

type Page = "devices" | "profiles" | "sessions" | "logs" | "settings";
const navigation = [
  { id: "devices", label: "设备", icon: Smartphone },
  { id: "profiles", label: "投屏方案", icon: SlidersHorizontal },
  { id: "sessions", label: "会话", icon: Activity },
  { id: "logs", label: "日志", icon: ListFilter },
  { id: "settings", label: "设置", icon: Settings2 },
] as const;

export default function App() {
  const { data, error, reload, setStore } = useBackend();
  const [page, setPage] = useState<Page>("devices");
  const [toast, setToast] = useState<{ message: string; tone: "success" | "error" | "info" } | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const notify: Notice = useCallback((message, tone = "info") => {
    clearTimeout(timer.current); setToast({ message, tone });
    timer.current = window.setTimeout(() => setToast(null), tone === "error" ? 12000 : 6000);
  }, []);
  useEffect(() => () => clearTimeout(timer.current), []);
  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => { const theme = data?.store.settings.theme ?? "dark"; document.documentElement.dataset.theme = theme === "system" ? (media.matches ? "dark" : "light") : theme; };
    apply(); media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [data?.store.settings.theme]);
  if (!data) return <div className="startup"><div className="brand-icon"><MonitorSmartphone size={36} /></div><h1>MoConnect</h1>{error ? <><div className="banner error">无法连接桌面后端：{error}</div><p className="hint">请通过 Tauri 桌面入口运行。单独的浏览器页面不提供 adb / scrcpy 功能。</p><Button onClick={() => void reload()}>重新连接</Button></> : <p>正在加载桌面服务…</p>}</div>;
  const live = data.sessions.filter(activeSession).length;
  return <div className="app-shell"><aside className="sidebar"><div className="brand"><div className="brand-icon"><MonitorSmartphone size={24} /></div><div><b>MoConnect</b><small>PHONE, MEET DESKTOP</small></div></div>
    <nav aria-label="主导航">{navigation.map(({ id, label, icon: Icon }) => <button className={page === id ? "active" : ""} onClick={() => setPage(id)} key={id}><Icon size={19} /><span>{label}</span>{id === "sessions" && live > 0 && <em>{live}</em>}</button>)}</nav>
    <div className="runtime-status"><span className={`status-dot ${data.deviceError || data.runtimeMissing.length ? "bad" : ""}`} /><div><b>{data.deviceError || data.runtimeMissing.length ? "服务需要检查" : "内置运行环境"}</b><small>scrcpy 5.0.1 · bundled adb</small></div><span className="version">v0.1</span></div></aside>
    <main className="main-content">{page === "devices" && <Devices data={data} notify={notify} />}{page === "profiles" && <Profiles store={data.store} setStore={setStore} notify={notify} />}{page === "sessions" && <Sessions sessions={data.sessions} notify={notify} />}{page === "logs" && <Logs data={data} notify={notify} reload={reload} />}{page === "settings" && <Settings data={data} notify={notify} setStore={setStore} />}</main>
    {toast && <div role="status" className={`toast ${toast.tone}`}>{toast.tone === "error" ? <CircleAlert size={20} /> : <CircleCheck size={20} />}<p>{toast.message}</p><button aria-label="关闭通知" onClick={() => setToast(null)}><X size={17} /></button></div>}
  </div>;
}