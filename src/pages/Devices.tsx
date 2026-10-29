import { useState } from "react";
import { Play, Plus, RefreshCw, Smartphone, Square, Wifi, Cable, Info, Unplug } from "lucide-react";
import { call } from "../lib/api";
import { activeSession, deviceLabels, sessionLabels, type Device, type Notice, type Snapshot } from "../lib/types";
import { Button, Empty, Modal, useAction } from "../components/ui";
import { PairingDialog } from "../components/PairingDialog";

export function Devices({ data, notify }: { data: Snapshot; notify: Notice }) {
  const [adding, setAdding] = useState(false);
  const [selected, setSelected] = useState<Record<string, string>>({});
  const [details, setDetails] = useState<{ device: Device; kind: string; text: string } | null>(null);
  const { busy, run } = useAction(notify);
  const start = (device: Device) => run(device.serial, async () => {
    const profile = data.store.profiles.find(p => p.id === selected[device.serial]) ?? data.store.profiles[0];
    if (!profile) throw new Error("请先创建一个投屏方案");
    await call("start_session", { serial: device.serial, profile });
    notify(`正在启动方案：${profile.name}`, "info");
  });
  return <>
    <div className="page-heading"><div><p className="eyebrow">DEVICE WORKSPACE</p><h1>你的设备</h1><p>有线连接，或把手机无线连接到这里。</p></div>
      <div className="actions"><Button busy={busy === "refresh"} onClick={() => void run("refresh", async () => { await call("refresh_devices"); })}><RefreshCw size={16} />刷新</Button>
        <Button variant="primary" onClick={() => setAdding(true)}><Plus size={17} />添加设备</Button></div></div>
    {data.deviceError && <div className="banner error">设备服务：{data.deviceError}</div>}
    {data.runtimeMissing.length > 0 && <div className="banner error">内置运行时缺少：{data.runtimeMissing.join("、")}</div>}
    <div className="stats"><div><b>{data.devices.filter(d => d.status === "device").length}</b><span>已连接</span></div><div><b>{data.sessions.filter(activeSession).length}</b><span>活跃会话</span></div><div><b>{data.store.profiles.length}</b><span>投屏方案</span></div></div>
    {data.devices.length === 0 ? <Empty title="还没有发现手机"><p>USB：打开开发者选项和 USB 调试，再用数据线连接。</p><p>无线：Android 11+ 可使用配对码或二维码连接。</p><Button variant="primary" onClick={() => setAdding(true)}>连接第一台设备</Button></Empty> :
      <div className="device-grid">{data.devices.map(device => {
        const session = data.sessions.find(s => s.serial === device.serial && activeSession(s));
        return <article className="device-card" key={device.serial}>
          <div className="device-top"><span className="device-icon"><Smartphone size={28} /></span><span className={`badge ${device.status === "device" ? "green" : "amber"}`}>{deviceLabels[device.status] ?? device.status}</span></div>
          <h2>{device.model}</h2><div className="connection">{device.connection === "Wi-Fi" ? <Wifi size={14} /> : <Cable size={14} />}{device.connection}<span>· {device.product || "Android"}</span></div>
          <code className="serial" title={device.serial}>{device.serial}</code>
          {device.status === "unauthorized" && <p className="hint">请解锁手机，在弹窗中允许这台电脑进行 USB 调试。</p>}
          {session ? <div className="session-inline"><span className="pulse" /><span>{session.profileName} · {sessionLabels[session.status] ?? session.status}</span>
            <Button variant="danger" busy={busy === session.id} disabled={session.status === "stopping"} onClick={() => void run(session.id, async () => { await call("stop_session", { id: session.id }); })}><Square size={14} />停止</Button></div> :
            <><label className="field compact"><span>启动方案</span><select value={selected[device.serial] ?? data.store.profiles[0]?.id ?? ""} onChange={e => setSelected(s => ({ ...s, [device.serial]: e.target.value }))}>{data.store.profiles.map(p => <option value={p.id} key={p.id}>{p.name}</option>)}</select></label>
              <div className="device-buttons"><Button variant="primary" busy={busy === device.serial} disabled={!!busy || device.status !== "device"} onClick={() => void start(device)}><Play size={16} />启动所选方案</Button></div></>}
          <div className="card-footer"><Button variant="ghost" disabled={!!busy || device.status !== "device"} onClick={() => setDetails({ device, kind: "encoders", text: "选择信息类型并点击读取。读取时会临时运行设备端服务。" })}><Info size={15} />设备信息</Button>
            {device.connection === "Wi-Fi" && <Button variant="ghost" disabled={!!busy || !!session} onClick={() => void run(`disconnect-${device.serial}`, async () => { notify(await call<string>("disconnect_device", { serial: device.serial }), "info"); })}><Unplug size={15} />断开</Button>}</div>
        </article>;
      })}</div>}
    {adding && <PairingDialog devices={data.devices} notify={notify} onClose={() => setAdding(false)} />}
    {details && <Modal title={`${details.device.model} · 设备信息`} wide onClose={() => setDetails(null)}><div className="actions"><select value={details.kind} onChange={e => setDetails({ ...details, kind: e.target.value })}><option value="encoders">编码器</option><option value="displays">显示器</option><option value="cameras">摄像头</option><option value="apps">已安装应用</option></select>
      <Button busy={busy === "query"} onClick={() => void run("query", async () => { const text = await call<string>("query_device", { serial: details.device.serial, kind: details.kind }); setDetails({ ...details, text }); })}>读取信息</Button></div><pre className="output">{details.text}</pre></Modal>}
  </>;
}