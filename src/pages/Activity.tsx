import { useEffect, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { Download, Headphones, MonitorPlay, Square, Trash2 } from "lucide-react";
import { call } from "../lib/api";
import { activeSession, sessionLabels, type Notice, type Session, type Snapshot } from "../lib/types";
import { Button, Empty, duration, useAction } from "../components/ui";

export function Sessions({ sessions, notify }: { sessions: Session[]; notify: Notice }) {
  const [now, setNow] = useState(Math.floor(Date.now() / 1000));
  const { busy, run } = useAction(notify);
  const current = sessions.filter(activeSession);
  useEffect(() => { const timer = window.setInterval(() => setNow(Math.floor(Date.now() / 1000)), 1000); return () => clearInterval(timer); }, []);
  return <><div className="page-heading"><div><p className="eyebrow">LIVE SESSIONS</p><h1>当前会话</h1><p>只显示当前连接中、运行中或停止中的任务。</p></div><Button variant="danger" disabled={current.length === 0 || !!busy} busy={busy === "all"} onClick={() => void run("all", async () => { await call("stop_all_sessions"); notify("已请求停止全部会话", "info"); })}><Square size={16} />停止全部</Button></div>
    {current.length === 0 ? <Empty title="当前没有运行中的会话">在设备页选择方案，然后点击“启动所选方案”。</Empty> : <div className="session-list">{[...current].reverse().map(s => <article className="panel session-card" key={s.id}><div className="session-symbol">{s.audioOnly ? <Headphones size={26} /> : <MonitorPlay size={26} />}</div><div className="grow"><div className="actions"><h3>{s.profileName}</h3><span className="badge green">{sessionLabels[s.status] ?? s.status}</span></div><code className="serial">{s.serial}</code><p className="muted">{s.message}</p><small>PID {s.pid} · {new Date(s.startedAt * 1000).toLocaleString()} · {duration(s.startedAt, now)}</small></div>
      <Button variant="danger" busy={busy === s.id} disabled={s.status === "stopping" || !!busy} onClick={() => void run(s.id, async () => { await call("stop_session", { id: s.id }); })}><Square size={15} />停止</Button></article>)}</div>}
    <div className="banner">关闭主窗口默认缩到托盘，不会停止音频。退出软件会停止其管理的全部会话，但不会关闭系统共用的 adb server。</div></>;
}

export function Logs({ data, notify, reload }: { data: Snapshot; notify: Notice; reload: () => Promise<void> }) {
  const [level, setLevel] = useState("all");
  const [serial, setSerial] = useState("all");
  const [search, setSearch] = useState("");
  const { busy, run } = useAction(notify);
  const serials = Array.from(new Set(data.logs.map(l => l.serial).filter(Boolean)));
  const filtered = data.logs.filter(l => (level === "all" || l.level === level) && (serial === "all" || l.serial === serial) && l.message.toLowerCase().includes(search.toLowerCase()));
  return <><div className="page-heading"><div><p className="eyebrow">DIAGNOSTICS</p><h1>运行日志</h1><p>保留本次运行最近 2,000 条日志，退出即清空。</p></div><div className="actions"><Button busy={busy === "export"} onClick={() => void run("export", async () => { const path = await save({ defaultPath: `moconnect-${new Date().toISOString().slice(0, 10)}.txt`, filters: [{ name: "文本日志", extensions: ["txt"] }] }); if (path) { await call("export_logs", { path }); notify("日志已导出（全部缓冲日志）", "success"); } })}><Download size={16} />导出</Button><Button variant="ghost" busy={busy === "clear"} onClick={() => void run("clear", async () => { await call("clear_logs"); await reload(); })}><Trash2 size={16} />清空</Button></div></div>
    <div className="toolbar"><input placeholder="搜索日志内容…" value={search} onChange={e => setSearch(e.target.value)} /><select aria-label="日志级别" value={level} onChange={e => setLevel(e.target.value)}><option value="all">全部级别</option><option value="info">INFO</option><option value="warn">WARN</option><option value="error">ERROR</option></select><select aria-label="设备筛选" value={serial} onChange={e => setSerial(e.target.value)}><option value="all">全部设备</option>{serials.map(s => <option key={s} value={s}>{s}</option>)}</select><span className="muted">{filtered.length} 条</span></div>
    <div className="log-console">{filtered.length === 0 ? <Empty title="没有匹配的日志">启动会话后，日志会实时显示在这里。</Empty> : filtered.map((l, i) => <div className={`log-line ${l.level}`} key={`${l.timestamp}-${i}`}><time>{new Date(l.timestamp * 1000).toLocaleTimeString()}</time><span>{l.level.toUpperCase()}</span><code title={l.serial}>{l.serial.slice(0, 18) || "APP"}</code><p>{l.message}</p></div>)}</div><p className="hint">导出前请留意日志中的设备序列号、IP 地址、应用包名与文件路径等信息。</p></>;
}