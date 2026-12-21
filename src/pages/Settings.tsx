import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { Save, Info, Power, FileText } from "lucide-react";
import { call, errorText } from "../lib/api";
import { activeSession, type Notice, type RuntimeInfo, type Settings as SettingsModel, type Snapshot, type Store, type UpdateInfo, type UpdateProgress } from "../lib/types";
import { Button, Field, Modal, Toggle, useAction } from "../components/ui";

const mb = (bytes: number) => (bytes / 1024 / 1024).toFixed(1);
const phases = { downloading: "正在下载安装包", verifying: "正在校验安装包", installing: "正在退出，安装完成后将自动重启" };
const proxyModes = [["auto", "自动"], ["off", "关闭"], ["custom", "自定义"]] as const;

function UpdateDialog({ progress }: { progress: UpdateProgress }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);
  const { downloaded, total, phase } = progress;
  const percent = total ? Math.min(100, Math.floor(downloaded / total * 100)) : 0;
  return <dialog className="modal" ref={ref} aria-label="更新 MoConnect" onCancel={e => e.preventDefault()}>
    <div className="modal-content update-progress">
      <div className="section-heading"><h3 role="status">{phases[phase]}</h3><span>{percent}%</span></div>
      <progress value={percent} max={100} aria-label="下载进度" />
      <small>{mb(downloaded)} / {mb(total)} MB</small>
    </div>
  </dialog>;
}

export function Settings({ data, setStore, notify, onOpenLogs }: { data: Snapshot; setStore: (store: Store) => void; notify: Notice; onOpenLogs: () => void }) {
  const [draft, setDraft] = useState<SettingsModel>({ ...data.store.settings });
  const [port, setPort] = useState(String(data.store.settings.adbPort));
  const [autostart, setAutostart] = useState(false);
  const [startupError, setStartupError] = useState("");
  const [runtime, setRuntime] = useState<RuntimeInfo | null>(null);
  const [licenses, setLicenses] = useState<string | null>(null);
  const [confirmExit, setConfirmExit] = useState(false);
  const [proxyResult, setProxyResult] = useState<number | string | null>(null);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [confirmUpdate, setConfirmUpdate] = useState(false);
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  const { busy, run } = useAction(notify);
  const network = { mode: draft.updateProxyMode, proxy: draft.updateProxy.trim() };
  const proxySummary = {
    auto: `跟随系统代理：${data.systemProxy ?? "当前未检测到，将直连"}`,
    off: "已关闭，直连 GitHub",
    custom: network.proxy ? `自定义代理：${network.proxy}` : "请输入本地代理地址",
  }[network.mode];
  const testProxy = () => run("proxy", async () => {
    setProxyResult(null);
    try {
      setProxyResult(await call<number>("test_update_proxy", network));
    } catch (error) {
      setProxyResult(errorText(error));
    }
  });
  const checkUpdate = () => run("check", async () => {
    setUpdate(null);
    setUpdate(await call<UpdateInfo>("check_update", network));
  });
  const installUpdate = () => run("install", async () => {
    if (!update) return;
    setConfirmUpdate(false);
    const off = await listen<UpdateProgress>("update-progress", event => setProgress(event.payload));
    setProgress({ phase: "downloading", downloaded: 0, total: update.assetSize });
    try {
      await call("install_update", { version: update.latestVersion, ...network });
    } catch (error) {
      setProgress(null);
      throw error;
    } finally {
      off();
    }
  });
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
        <p className="hint">此处的文件检查不代表设备已连接。软件使用内置 scrcpy 与 adb；请勿单独替换其中的组件文件。</p></details>
    </section>
    <section className="panel">
      <h2>更新与网络</h2>
      <div className="setting-row">
        <div>
          <h3>代理</h3>
          <div className="setting-detail">
            <span>{proxySummary}</span>
            <span role="status" className={typeof proxyResult === "number" ? "text-success" : "text-error"}>
              {typeof proxyResult === "number" ? `连接正常 · ${proxyResult} ms` : proxyResult}
            </span>
          </div>
        </div>
        <div className="actions">
          <Button variant="ghost" busy={busy === "proxy"} disabled={!!busy} onClick={() => void testProxy()}>测试</Button>
          <div className="segmented" role="group" aria-label="更新代理模式">
            {proxyModes.map(([mode, label]) => <button key={mode} type="button" aria-pressed={network.mode === mode}
              disabled={busy === "proxy"} onClick={() => {
                setProxyResult(null);
                setDraft({ ...draft, updateProxyMode: mode });
              }}>{label}</button>)}
          </div>
        </div>
        {network.mode === "custom" && <input aria-label="自定义代理地址" placeholder="http://127.0.0.1:7897 或 socks5://127.0.0.1:7897"
          value={draft.updateProxy} spellCheck={false} disabled={busy === "proxy"} onChange={e => {
            setProxyResult(null);
            setDraft({ ...draft, updateProxy: e.target.value });
          }} />}
      </div>
      <div className="setting-row">
        <div>
          <h3>软件更新</h3>
          <div className="setting-detail" role="status">
            {!update ? `当前版本 v${data.appVersion}` : update.hasUpdate
              ? <span className="text-success">发现新版本 v{update.latestVersion}{update.assetUrl && ` · ${mb(update.assetSize)} MB`}</span>
              : "已是最新版本"}
          </div>
        </div>
        <div className="actions">
          <Button busy={busy === "check"} disabled={!!busy} onClick={() => void checkUpdate()}>检查更新</Button>
          {update?.hasUpdate && update.assetUrl && <Button variant="primary" disabled={!!busy} onClick={() => {
            if (data.sessions.some(activeSession)) setConfirmUpdate(true);
            else void installUpdate();
          }}>一键更新并重启</Button>}
        </div>
      </div>
      {update?.hasUpdate && !update.assetUrl && <p className="text-error">该版本暂未提供适用于当前平台的安装包。</p>}
      {update?.notes && <pre className="update-notes" aria-label="更新说明">{update.notes}</pre>}
    </section>
    <section className="panel">
      <div className="section-heading">
        <h2 className="actions">MoConnect <span className="badge">v{data.appVersion}</span></h2>
        <Button variant="ghost" busy={busy === "licenses"} onClick={() => void run("licenses", async () => setLicenses(await call<string>("third_party_licenses")))}>第三方许可</Button>
      </div>
      <p className="hint">让手机和电脑，靠近一点。基于 scrcpy 的安卓投屏与录制工具。</p>
      <Button variant="danger" onClick={() => setConfirmExit(true)}><Power size={14} />退出软件</Button>
    </section>
    {confirmUpdate && <Modal title="结束投屏并更新？" onClose={() => setConfirmUpdate(false)}>
      <p>下载完成后将结束全部投屏并保存正在录制的录像，然后自动安装更新并重启 MoConnect。</p>
      <div className="actions"><Button onClick={() => setConfirmUpdate(false)}>取消</Button>
        <Button variant="primary" onClick={() => void installUpdate()}>一键更新并重启</Button></div>
    </Modal>}
    {progress && <UpdateDialog progress={progress} />}
    {licenses !== null && <Modal title="第三方许可" wide onClose={() => setLicenses(null)}><p className="hint">以下为内置 scrcpy 随包许可文本。其他组件的版权与许可归各权利人所有。</p><pre className="output">{licenses}</pre></Modal>}
    {confirmExit && <Modal title="退出 MoConnect？" onClose={() => setConfirmExit(false)}><p>将结束全部投屏与录制。正在录制的文件会先保存，请稍候再关闭电脑。</p><div className="actions"><Button onClick={() => setConfirmExit(false)}>取消</Button><Button variant="danger" busy={busy === "exit"} onClick={() => void run("exit", async () => { await call("exit_app"); })}>保存并退出</Button></div></Modal>}
  </>;
}
