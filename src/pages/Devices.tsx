import { useEffect, useRef, useState } from "react";
import { join } from "@tauri-apps/api/path";
import { save } from "@tauri-apps/plugin-dialog";
import { Play, Plus, RefreshCw, Smartphone, Square, Wifi, Cable, Info, Unplug, MoreHorizontal, Circle, FolderOpen, Headphones } from "lucide-react";
import { call } from "../lib/api";
import { activeSession, deviceLabels, type Device, type Notice, type Profile, type Session, type Snapshot } from "../lib/types";
import { Button, Empty, Field, Modal, duration, useAction } from "../components/ui";
import { PairingDialog } from "../components/PairingDialog";

const fileName = (path: string) => path.split(/[\\/]/).pop() || path;
const timestamp = () => {
  const date = new Date();
  return `${date.getFullYear()}${String(date.getMonth() + 1).padStart(2, "0")}${String(date.getDate()).padStart(2, "0")}_${String(date.getHours()).padStart(2, "0")}${String(date.getMinutes()).padStart(2, "0")}${String(date.getSeconds()).padStart(2, "0")}_${String(date.getMilliseconds()).padStart(3, "0")}`;
};

export function Devices({ data, notify }: { data: Snapshot; notify: Notice }) {
  const [adding, setAdding] = useState(false);
  const [selected, setSelected] = useState<Record<string, string>>({});
  const [details, setDetails] = useState<{ device: Device; kind: string; text: string } | null>(null);
  const [record, setRecord] = useState<{ device: Device; profile: Profile; path: string; includeAudio: boolean } | null>(null);
  const [pathError, setPathError] = useState("");
  const [showAll, setShowAll] = useState(false);
  const [confirmStop, setConfirmStop] = useState(false);
  const [now, setNow] = useState(() => Math.floor(Date.now() / 1000));
  const previous = useRef(new Map(data.sessions.map(s => [s.id, s.status])));
  const { busy, run } = useAction(notify);
  const active = data.sessions.filter(activeSession);
  const ticking = active.length > 0;
  useEffect(() => {
    if (!ticking) return;
    const timer = window.setInterval(() => setNow(Math.floor(Date.now() / 1000)), 1000);
    return () => window.clearInterval(timer);
  }, [ticking]);
  useEffect(() => {
    for (const session of data.sessions) {
      const before = previous.current.get(session.id);
      if (before && ["starting", "running", "stopping"].includes(before) && !activeSession(session)) {
        if (session.recordPath) notify(session.recordingState === "saved" ? "录制已保存，可在“最近录制”中查看" : session.message, session.recordingState === "saved" ? "success" : "error");
        else if (session.status === "error") notify(session.message, "error");
      }
    }
    previous.current = new Map(data.sessions.map(s => [s.id, s.status]));
  }, [data.sessions, notify]);
  const profileFor = (device: Device) => {
    const profile = data.store.profiles.find(p => p.id === selected[device.serial]) ?? data.store.profiles[0];
    if (!profile) throw new Error("请先创建一个投屏方案");
    return profile;
  };
  const start = (device: Device) => run(device.serial, async () => {
    await call("start_session", { serial: device.serial, profile: profileFor(device), recording: null });
  });
  const prepareRecord = (device: Device) => {
    const profile = profileFor(device);
    setPathError("");
    setRecord({ device, profile: structuredClone(profile), includeAudio: profile.audio, path: "" });
  };
  const recordSerial = record?.device.serial;
  const recordModel = record?.device.model;
  useEffect(() => {
    if (!recordSerial || !recordModel) return;
    let cancelled = false;
    const name = recordModel.replace(/[<>:"/\\|?*\x00-\x1f]/g, "_").slice(0, 60) || "手机";
    void (async () => {
      try {
        const directory = await call<string>("recording_directory");
        const target = await join(directory, `${name}_${timestamp()}.mp4`);
        if (!cancelled) setRecord(current => current && !current.path ? { ...current, path: target } : current);
      } catch {
        if (!cancelled) setPathError("无法准备默认保存位置，请点击“更改”选择录像文件。");
      }
    })();
    return () => { cancelled = true; };
  }, [recordSerial, recordModel]);
  const stop = (session: Session) => void run(session.id, async () => { await call("stop_session", { id: session.id }); });
  const visibleDevices = [...data.devices];
  for (const session of active) {
    if (!visibleDevices.some(d => d.serial === session.serial)) visibleDevices.push({ serial: session.serial, model: "连接已断开的手机", product: "", status: "offline", connection: "" });
  }
  const records = showAll ? data.store.recordings : data.store.recordings.slice(0, 4);
  return <>
    <div className="page-heading"><h1>设备</h1><div className="actions">
      {active.length > 1 && <Button variant="ghost" onClick={() => setConfirmStop(true)}>停止全部</Button>}
      <Button disabled={!!busy} title="刷新设备" aria-label="刷新设备" onClick={() => void run("refresh", async () => { await call("refresh_devices"); })}><RefreshCw size={15} className={busy === "refresh" ? "spin" : ""} /></Button>
      <Button variant="primary" onClick={() => setAdding(true)}><Plus size={16} />连接手机</Button>
    </div></div>
    {data.deviceError && <details className="banner error"><summary>暂时无法查找手机，请检查连接后刷新。</summary><p>{data.deviceError}</p></details>}
    {data.runtimeMissing.length > 0 && <details className="banner error"><summary>软件组件不完整，请重新安装。</summary><p>缺少：{data.runtimeMissing.join("、")}</p></details>}
    {visibleDevices.length === 0 ? <Empty title="连接你的手机"><p>用数据线连接，并在手机上允许 USB 调试。</p><p>也可以点击“连接手机”，使用无线连接。</p><Button variant="primary" onClick={() => setAdding(true)}><Wifi size={15} />无线连接</Button></Empty> :
      <div className="device-list">{visibleDevices.map(device => {
        const current = active.find(s => s.serial === device.serial);
        const recording = current?.recordPath ? current : undefined;
        const profile = data.store.profiles.find(p => p.id === selected[device.serial]) ?? data.store.profiles[0];
        const failed = [...data.sessions].reverse().find(s => s.serial === device.serial && s.recordPath);
        return <article className="device-row" key={device.serial}>
          <div className="device-summary"><span className="device-icon"><Smartphone size={22} /></span><div className="grow"><h2>{device.model}</h2><div className="device-meta">{device.connection === "Wi-Fi" ? <Wifi size={12} /> : <Cable size={12} />}{device.connection || "未连接"}<span>· {deviceLabels[device.status] ?? device.status}</span></div></div>
            {current && <span className={`badge ${recording ? "recording" : "green"}`}><span className={recording ? "record-dot" : "status-dot"} />{current.status === "stopping" || current.recordingState === "finalizing" ? recording ? "正在保存…" : "正在结束" : current.status === "starting" ? "正在连接" : recording ? "投屏并录制中" : current.audioOnly ? "声音播放中" : "投屏中"}</span>}
            <details className="device-more"><summary aria-label={`${device.model} 更多操作`} title="更多操作"><MoreHorizontal size={18} /></summary><div className="device-menu"><Button variant="ghost" disabled={!!busy || device.status !== "device"} onClick={e => { e.currentTarget.closest("details")?.removeAttribute("open"); setDetails({ device, kind: "encoders", text: "选择信息类型后，点击读取。" }); }}><Info size={14} />设备详情</Button>
              {device.connection === "Wi-Fi" && <Button variant="ghost" disabled={!!busy || !!current} onClick={() => void run(`disconnect-${device.serial}`, async () => { await call("disconnect_device", { serial: device.serial }); notify("已断开手机连接"); })}><Unplug size={14} />断开连接</Button>}</div></details>
          </div>
          {device.status === "unauthorized" && <p className="hint">请解锁手机，在弹窗中允许这台电脑进行 USB 调试。</p>}
          <div className="device-controls"><select aria-label={`${device.model} 使用方案`} disabled={!!busy || !!current} value={selected[device.serial] ?? data.store.profiles[0]?.id ?? ""} onChange={e => setSelected(s => ({ ...s, [device.serial]: e.target.value }))}>{data.store.profiles.map(p => <option value={p.id} key={p.id}>{p.name}</option>)}</select><span className="spacer" />
            {current ? <Button variant={recording ? "danger" : "default"} disabled={!!busy || current.status === "stopping" || current.recordingState === "finalizing"} busy={busy === current.id} onClick={() => stop(current)}><Square size={13} />{current.status === "stopping" || current.recordingState === "finalizing" ? recording ? "正在保存…" : "正在结束" : recording ? "结束并保存" : current.audioOnly ? "停止播放" : "停止投屏"}</Button> : <><Button variant="primary" busy={busy === device.serial} disabled={!!busy || device.status !== "device" || !profile} onClick={() => void start(device)}>{profile?.video ? <Play size={14} /> : <Headphones size={14} />}{profile?.video ? "投屏" : "听声音"}</Button>
              {profile?.video && <Button disabled={!!busy || device.status !== "device"} onClick={() => prepareRecord(device)}><Circle size={13} />投屏并录制</Button>}</>}
          </div>
          {recording && <div className="actions"><span className="recording-note">{recording.status === "starting" ? "正在准备录像…" : recording.status === "stopping" || recording.recordingState === "finalizing" ? "录像保存后将结束投屏" : duration(recording.startedAt, now)}</span><span className="grow recording-note" title={recording.recordPath ?? ""}>{fileName(recording.recordPath ?? "")}</span></div>}
          {current && <p className="recording-note">更换方案或录制模式，请先结束当前任务。</p>}
          {!current && failed?.recordingState === "error" && <p className="text-error recording-note">{failed.message}</p>}
        </article>;
      })}</div>}
    {records.length > 0 && <section className="recording-history"><div className="section-heading"><h2>最近录制</h2>{data.store.recordings.length > 4 && <Button variant="ghost" onClick={() => setShowAll(!showAll)}>{showAll ? "收起" : "查看全部"}</Button>}</div>{records.map(item => <div className="recording-file" key={item.id}>{item.audioOnly ? <Headphones size={17} className="muted" /> : <Circle size={17} className="muted" />}<div className="grow"><b title={item.path}>{fileName(item.path)}</b><small>{item.deviceName} · {new Date(item.finishedAt * 1000).toLocaleString()} · {duration(item.startedAt, item.finishedAt)}</small></div><Button variant="ghost" aria-label={`打开 ${fileName(item.path)} 所在文件夹`} title="打开所在文件夹" busy={busy === item.id} onClick={() => void run(item.id, async () => { await call("reveal_recording", { id: item.id }); })}>{busy !== item.id && <FolderOpen size={16} />}</Button></div>)}</section>}
    {adding && <PairingDialog devices={data.devices} notify={notify} onClose={() => setAdding(false)} />}
    {record && <Modal title="投屏并录制" onClose={() => { if (!busy) setRecord(null); }}>
      <Field label="声音"><select value={record.includeAudio ? "yes" : "no"} disabled={!!busy} onChange={e => setRecord({ ...record, includeAudio: e.target.value === "yes" })}><option value="yes">手机画面与声音</option><option value="no">仅手机画面</option></select></Field>
      <Field label="保存到"><div className="file-choice"><div><b>{record.path ? fileName(record.path) : pathError ? "请选择保存位置" : "正在准备保存位置…"}</b>{record.path && <small>{record.path.slice(0, -fileName(record.path).length)}</small>}</div><Button disabled={!!busy} busy={busy === "record-path"} onClick={() => void run("record-path", async () => {
        const path = await save({ defaultPath: record.path || `MoConnect_${timestamp()}.mp4`, filters: [{ name: "视频", extensions: ["mp4", "mkv"] }] });
        if (path) { setRecord(current => current ? { ...current, path } : current); setPathError(""); }
      })}><FolderOpen size={15} />更改</Button></div></Field>
      {pathError && !record.path && <p className="text-error">{pathError}</p>}
      <p className="hint">开始后会同时显示手机画面并保存录像。结束投屏时完成保存，不覆盖同名文件。{record.includeAudio && "部分应用可能不允许录制声音。"}</p>
      <div className="actions"><Button disabled={!!busy} onClick={() => setRecord(null)}>取消</Button><Button variant="primary" busy={busy === "record-start"} disabled={!!busy || !record.path || active.some(session => session.serial === record.device.serial)} onClick={() => void run("record-start", async () => {
        await call("start_session", { serial: record.device.serial, profile: record.profile, recording: { path: record.path, includeAudio: record.includeAudio } });
        setRecord(null);
      })}><Play size={14} />开始投屏并录制</Button></div>
    </Modal>}
    {confirmStop && <Modal title="结束全部任务？" onClose={() => setConfirmStop(false)}><p>将结束当前投屏和声音播放，正在录制的文件会先保存。</p><div className="actions"><Button onClick={() => setConfirmStop(false)}>取消</Button><Button variant="danger" busy={busy === "stop-all"} onClick={() => void run("stop-all", async () => { await call("stop_all_sessions"); setConfirmStop(false); })}>结束并保存</Button></div></Modal>}
    {details && <Modal title={`${details.device.model} · 设备详情`} wide onClose={() => setDetails(null)}><code className="serial">{details.device.serial}</code><div className="actions"><select aria-label="设备信息类型" value={details.kind} onChange={e => setDetails({ ...details, kind: e.target.value })}><option value="encoders">编码器</option><option value="displays">显示器</option><option value="cameras">摄像头</option><option value="apps">已安装应用</option></select><Button busy={busy === "query"} onClick={() => void run("query", async () => { const text = await call<string>("query_device", { serial: details.device.serial, kind: details.kind }); setDetails({ ...details, text }); })}>读取</Button></div><pre className="output">{details.text}</pre></Modal>}
  </>;
}