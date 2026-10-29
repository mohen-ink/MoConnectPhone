import { useCallback, useEffect, useRef, useState } from "react";
import { ArrowLeft, CircleCheck, CircleAlert, Settings2, SlidersHorizontal, Smartphone, X } from "lucide-react";
import { useBackend } from "./lib/api";
import { activeSession, type Notice } from "./lib/types";
import { Button } from "./components/ui";
import { TitleBar } from "./components/TitleBar";
import { Devices } from "./pages/Devices";
import { Profiles } from "./pages/Profiles";
import { Logs } from "./pages/Activity";
import { Settings } from "./pages/Settings";

type Page = "devices" | "profiles" | "logs" | "settings";
const navigation = [
  { id: "devices", label: "设备", icon: Smartphone },
  { id: "profiles", label: "方案", icon: SlidersHorizontal },
  { id: "settings", label: "设置", icon: Settings2 },
] as const;

export default function App() {
  const { data, error, reload, setStore } = useBackend();
  const [page, setPage] = useState<Page>("devices");
  const [toast, setToast] = useState<{ message: string; tone: "success" | "error" | "info" } | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const notify: Notice = useCallback((message, tone = "info") => {
    clearTimeout(timer.current); setToast({ message, tone });
    timer.current = window.setTimeout(() => setToast(null), tone === "error" ? 12000 : 5000);
  }, []);
  useEffect(() => () => clearTimeout(timer.current), []);
  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => { const theme = data?.store.settings.theme ?? "dark"; document.documentElement.dataset.theme = theme === "system" ? (media.matches ? "dark" : "light") : theme; };
    apply(); media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [data?.store.settings.theme]);
  const live = new Set(data?.sessions.filter(activeSession).map(session => session.serial) ?? []).size;
  return <div className="app-shell">
    <TitleBar notify={notify} />
    {data ? <>
      <div className="app-navigation"><nav aria-label="主导航">{navigation.map(({ id, label, icon: Icon }) => <button type="button" aria-current={page === id || (id === "settings" && page === "logs") ? "page" : undefined} className={page === id || (id === "settings" && page === "logs") ? "active" : ""} onClick={() => setPage(id)} key={id}><Icon size={15} /><span>{label}</span></button>)}</nav>
        {live > 0 && <span className="live-count"><span className="status-dot" />{live} 台使用中</span>}
      </div>
      <main className="main-content">
        {page === "devices" && <Devices data={data} notify={notify} />}
        {page === "profiles" && <Profiles store={data.store} setStore={setStore} notify={notify} />}
        {page === "logs" && <><Button variant="ghost" className="back-button" onClick={() => setPage("settings")}><ArrowLeft size={14} />返回设置</Button><Logs data={data} notify={notify} reload={reload} /></>}
        {page === "settings" && <Settings data={data} notify={notify} setStore={setStore} onOpenLogs={() => setPage("logs")} />}
      </main>
    </> : <main className="startup"><h1>MoConnect</h1>{error ? <><p>暂时无法启动，请重试。</p><Button onClick={() => void reload()}>重试</Button><details className="technical-details"><summary>查看详情</summary><pre className="output">{error}</pre></details></> : <p>正在准备连接…</p>}</main>}
    {toast && <div role="status" className={`toast ${toast.tone}`}>{toast.tone === "error" ? <CircleAlert size={18} /> : <CircleCheck size={18} />}<p>{toast.message}</p><button aria-label="关闭通知" onClick={() => setToast(null)}><X size={16} /></button></div>}
  </div>;
}