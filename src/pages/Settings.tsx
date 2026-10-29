import { useEffect, useState } from "react";
import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { Save, Info, Power, FileText } from "lucide-react";
import { call, errorText } from "../lib/api";
import type { Notice, RuntimeInfo, Settings as SettingsModel, Snapshot, Store } from "../lib/types";
import { Button, Field, Modal, Toggle, useAction } from "../components/ui";

export function Settings({ data, setStore, notify, onOpenLogs }: { data: Snapshot; setStore: (store: Store) => void; notify: Notice; onOpenLogs: () => void }) {
  const [draft, setDraft] = useState<SettingsModel>({ ...data.store.settings });
  const [port, setPort] = useState(String(data.store.settings.adbPort));
  const [autostart, setAutostart] = useState(false);
  const [startupError, setStartupError] = useState("");
  const [runtime, setRuntime] = useState<RuntimeInfo | null>(null);
  const [licenses, setLicenses] = useState<string | null>(null);
  const [confirmExit, setConfirmExit] = useState(false);
  const { busy, run } = useAction(notify);
  useEffect(() => { let alive = true; void isEnabled().then(v => { if (alive) setAutostart(v); }).catch(e => { if (alive) setStartupError(errorText(e)); }); return () => { alive = false; }; }, []);
  return <><div className="page-heading"><h1>设置</h1><Button variant="primary" busy={busy === "save"} onClick={() => void run("save", async () => {
    const value = Number(port);
    if (!Number.isInteger(value) || value < 1024 || value > 65535) throw new Error("端口应为 1024–65535 的整数");
    setStore(await call<Store>("save_settings", { settings: { ...draft, adbPort: value } }));
    notify("设置已保存", "success");
  })}><Save size={15} />保存</Button></div>
    <section className="panel"><h2>外观与启动</h2><div className="form-grid"><Field label="主题"><select value={draft.theme} onChange={e => setDraft({ ...draft, theme: e.target.value })}><option value="dark">深色</option><option value="light">浅色</option><option value="system">跟随系统</option></select></Field></div>
      <Toggle label="关闭窗口后留在托盘" checked={draft.closeToTray} hint="投屏与录制会继续。要完全关闭，请从托盘选择退出。" onChange={v => setDraft({ ...draft, closeToTray: v })} />
      <Toggle label="开机启动" checked={autostart} disabled={!!busy} hint="更改立即生效。" onChange={v => void run("autostart", async () => { if (v) await enable(); else await disable(); setAutostart(v); setStartupError(""); })} />{startupError && <p className="text-error">无法更改开机启动：{startupError}</p>}</section>
    <section className="panel"><div className="section-heading"><h2>帮助与诊断</h2><Button onClick={onOpenLogs}><FileText size={15} />查看日志</Button></div>
      <p className="hint">连接遇到问题时，可以在这里检查或导出日志。</p>
      <details className="technical-details"><summary>高级连接设置</summary><div className="form-grid"><Field label="ADB 端口" hint="通常无需修改，默认 5037。"><input value={port} inputMode="numeric" onChange={e => setPort(e.target.value)} /></Field></div><p className="hint">修改前请结束全部投屏、录制与二维码配对。如果你同时使用 Android Studio，其他端口仍可能与它争用 USB 设备。</p></details>
      <details className="technical-details"><summary>运行环境详情</summary><Button busy={busy === "runtime"} onClick={() => void run("runtime", async () => { setRuntime(await call<RuntimeInfo>("runtime_info")); })}><Info size={14} />检查版本</Button>
        <dl className="info-list"><dt>程序组件</dt><dd><code>{data.runtimeDirectory}</code></dd><dt>配置位置</dt><dd><code>{data.dataDirectory}</code></dd><dt>组件文件</dt><dd>{data.runtimeMissing.length ? <span className="text-error">缺少 {data.runtimeMissing.join("、")}</span> : "文件齐全"}</dd></dl>
        {runtime && <pre className="output">{runtime.adbVersion}{"\n\n"}{runtime.scrcpyVersion}</pre>}
        <p className="hint">此处的文件检查不代表设备已连接。软件使用内置 scrcpy 与 adb；请勿单独替换 DLL 文件。</p></details>
    </section>
    <section className="panel"><div className="section-heading"><h2>MoConnect <small>0.1.0</small></h2><Button variant="ghost" busy={busy === "licenses"} onClick={() => void run("licenses", async () => setLicenses(await call<string>("third_party_licenses")))}>第三方许可</Button></div><p className="hint">让手机和电脑，靠近一点。基于 scrcpy 的安卓投屏与录制工具。</p><Button variant="danger" onClick={() => setConfirmExit(true)}><Power size={14} />退出软件</Button></section>
    {licenses !== null && <Modal title="第三方许可" wide onClose={() => setLicenses(null)}><p className="hint">以下为内置 scrcpy 随包许可文本。其他组件的版权与许可归各权利人所有。</p><pre className="output">{licenses}</pre></Modal>}
    {confirmExit && <Modal title="退出 MoConnect？" onClose={() => setConfirmExit(false)}><p>将结束全部投屏与录制。正在录制的文件会先保存，请稍候再关闭电脑。</p><div className="actions"><Button onClick={() => setConfirmExit(false)}>取消</Button><Button variant="danger" busy={busy === "exit"} onClick={() => void run("exit", async () => { await call("exit_app"); })}>保存并退出</Button></div></Modal>}
  </>;
}