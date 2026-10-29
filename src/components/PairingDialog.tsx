import { useEffect, useRef, useState } from "react";
import QRCode from "qrcode";
import { QrCode, KeyRound, Cable, Wifi, RefreshCw } from "lucide-react";
import { call, errorText } from "../lib/api";
import type { Device, MdnsService, Notice, PairProgress, PairResult, PairTicket } from "../lib/types";
import { Button, Field, Modal, useAction } from "./ui";

type Tab = "qr" | "code" | "usb" | "manual";
export function PairingDialog({ devices, notify, onClose }: { devices: Device[]; notify: Notice; onClose: () => void }) {
  const [tab, setTab] = useState<Tab>("code");
  const [address, setAddress] = useState("");
  const [code, setCode] = useState("");
  const [connection, setConnection] = useState("");
  const [usb, setUsb] = useState(devices.find(d => d.connection === "USB" && d.status === "device")?.serial ?? "");
  const [ticket, setTicket] = useState<PairTicket | null>(null);
  const ticketRef = useRef<string | null>(null);
  const mounted = useRef(true);
  const [qr, setQr] = useState("");
  const [progress, setProgress] = useState<PairProgress | null>(null);
  const [result, setResult] = useState<{ ok: boolean; message: string } | null>(null);
  const [services, setServices] = useState<MdnsService[]>([]);
  const [remaining, setRemaining] = useState(0);
  const { busy, run } = useAction(notify);
  const cancel = () => {
    const id = ticketRef.current;
    ticketRef.current = null;
    if (id) void call("cancel_pairing", { id }).catch(() => undefined);
  };
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; cancel(); };
  }, []);
  useEffect(() => {
    if (!ticket) return;
    let active = true;
    const tick = async () => {
      setRemaining(Math.max(0, ticket.expiresAt - Math.floor(Date.now() / 1000)));
      try {
        const value = await call<PairProgress | null>("pairing_progress", { id: ticket.id });
        if (active && value) setProgress(value);
      } catch (e) { if (active) setResult({ ok: false, message: errorText(e) }); }
    };
    void tick();
    const interval = window.setInterval(() => void tick(), 1000);
    return () => { active = false; clearInterval(interval); };
  }, [ticket]);
  const switchTab = (next: Tab) => { cancel(); setTicket(null); setQr(""); setProgress(null); setResult(null); setTab(next); };
  const begin = () => run("qr", async () => {
    cancel(); setTicket(null); setQr(""); setProgress(null); setResult(null);
    const value = await call<PairTicket>("begin_pairing");
    if (!mounted.current) { await call("cancel_pairing", { id: value.id }); return; }
    ticketRef.current = value.id;
    setTicket(value);
    const image = await QRCode.toDataURL(value.qr, { width: 256, margin: 3, errorCorrectionLevel: "M" });
    if (mounted.current && ticketRef.current === value.id) setQr(image);
  });
  return <Modal title="添加 Android 设备" onClose={onClose} wide>
    <div className="tabs">{([
      ["code", "配对码", KeyRound], ["qr", "二维码", QrCode], ["usb", "USB 转无线", Cable], ["manual", "手动连接", Wifi],
    ] as const).map(([id, label, Icon]) => <button key={id} className={tab === id ? "active" : ""} disabled={!!busy} onClick={() => switchTab(id)}><Icon size={16} />{label}</button>)}</div>
    <div className="banner">手机和电脑需处于可相互访问的网络。Android 11+：开发者选项 → 无线调试。软件无法绕过手机端的调试开关与授权。</div>
    {tab === "code" && <form onSubmit={e => { e.preventDefault(); void run("pair", async () => {
      const value = await call<PairResult>("pair_device", { address, code, connection: connection.trim() || null });
      setCode(""); setResult({ ok: value.connected, message: value.message });
      notify(value.connected ? "已配对并连接" : "配对成功，仍需完成连接", value.connected ? "success" : "info");
    }); }}>
      <p className="hint">在手机点击“使用配对码配对设备”，填入弹窗中的配对地址和 6 位码。</p>
      <div className="form-grid"><Field label="配对 IP:端口"><input required value={address} onChange={e => setAddress(e.target.value)} placeholder="192.168.1.8:37123" /></Field>
        <Field label="6 位配对码"><input required value={code} onChange={e => setCode(e.target.value.replace(/\D/g, "").slice(0, 6))} inputMode="numeric" type="password" autoComplete="off" placeholder="••••••" pattern="[0-9]{6}" /></Field></div>
      <Field label="连接 IP:端口（选填）" hint="取自无线调试主页，通常与配对端口不同。留空会尝试自动发现。"><input value={connection} onChange={e => setConnection(e.target.value)} placeholder="192.168.1.8:41235" /></Field>
      <Button type="submit" variant="primary" busy={busy === "pair"} disabled={!!busy}>配对并连接</Button>
    </form>}
    {tab === "qr" && <div className="qr-layout"><div className="qr-frame">{qr ? <img src={qr} alt="Android 无线调试配对二维码" /> : <QrCode size={112} strokeWidth={1} />}</div><div><h3>扫码连接，无需输入配对码</h3><ol><li>在手机开启无线调试</li><li>选择“使用二维码配对设备”</li><li>扫描左侧二维码，等待自动连接</li></ol>
      {ticket && <p className="hint">有效时间：{remaining} 秒</p>}<Button variant="primary" busy={busy === "qr"} onClick={() => void begin()}><RefreshCw size={16} />{ticket ? "重新生成" : "生成二维码"}</Button>
      {progress && <div className={`banner ${progress.phase === "connected" ? "success" : ["error", "expired"].includes(progress.phase) ? "error" : ""}`}>{progress.message}</div>}</div></div>}
    {tab === "usb" && <div><div className="banner warning">USB 转无线会让设备在 5555 端口接受 ADB 连接。仅在可信局域网中使用；它与 Android 11+ 的安全无线配对不同。请保留 USB 线，直到连接成功。</div>
      <Field label="已授权的 USB 设备"><select value={usb} onChange={e => setUsb(e.target.value)}><option value="">请选择 USB 设备</option>{devices.filter(d => d.connection === "USB" && d.status === "device").map(d => <option key={d.serial} value={d.serial}>{d.model} · {d.serial}</option>)}</select></Field>
      <Button variant="primary" busy={busy === "usb"} disabled={!usb || !!busy} onClick={() => void run("usb", async () => { const message = await call<string>("usb_to_wifi", { serial: usb }); setResult({ ok: true, message }); notify("无线连接已建立", "success"); })}>启用 TCP/IP 并连接</Button></div>}
    {tab === "manual" && <form onSubmit={e => { e.preventDefault(); void run("connect", async () => { const message = await call<string>("connect_device", { address: connection }); setResult({ ok: true, message }); notify("设备已连接", "success"); }); }}>
      <Field label="连接 IP:端口" hint="填写无线调试主页地址，或 USB 转无线后的 IP:5555。"><input required value={connection} onChange={e => setConnection(e.target.value)} placeholder="192.168.1.8:41235" /></Field>
      <div className="actions"><Button type="submit" variant="primary" busy={busy === "connect"}>连接设备</Button><Button type="button" busy={busy === "mdns"} disabled={!!busy} onClick={() => void run("mdns", async () => setServices(await call<MdnsService[]>("mdns_services")))}>发现局域网设备</Button></div>
      {services.map(s => <button type="button" className="service-row" key={`${s.name}-${s.address}`} onClick={() => { if (s.kind.includes("connect")) setConnection(s.address); else notify("这是配对服务，请使用配对码或二维码入口", "info"); }}><span>{s.name}<small>{s.kind}</small></span><code>{s.address}</code></button>)}
    </form>}
    {result && <div role="status" className={`banner ${result.ok ? "success" : "warning"}`}>{result.message}</div>}
    <footer className="modal-footer"><span className="muted">配对凭据由 adb 管理，配对码不会写入配置或日志。</span><Button onClick={onClose}>完成</Button></footer>
  </Modal>;
}