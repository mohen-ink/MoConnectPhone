import { useEffect, useState } from "react";
import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { Save, Info, Power } from "lucide-react";
import { call, errorText } from "../lib/api";
import type { Notice, RuntimeInfo, Settings as SettingsModel, Snapshot, Store } from "../lib/types";
import { Button, Field, Modal, Toggle, useAction } from "../components/ui";

export function Settings({ data, setStore, notify }: { data: Snapshot; setStore: (store: Store) => void; notify: Notice }) {
  const [draft, setDraft] = useState<SettingsModel>({ ...data.store.settings });
  const [port, setPort] = useState(String(data.store.settings.adbPort));
  const [autostart, setAutostart] = useState(false);
  const [startupError, setStartupError] = useState("");
  const [runtime, setRuntime] = useState<RuntimeInfo | null>(null);
  const [confirmExit, setConfirmExit] = useState(false);
  const { busy, run } = useAction(notify);
  useEffect(() => { let alive = true; void isEnabled().then(v => { if (alive) setAutostart(v); }).catch(e => { if (alive) setStartupError(errorText(e)); }); return () => { alive = false; }; }, []);
  return <><div className="page-heading"><div><p className="eyebrow">PREFERENCES</p><h1>设置</h1><p>连接方式、桌面行为与内置运行环境。</p></div><Button variant="primary" busy={busy === "save"} onClick={() => void run("save", async () => {
    const value = Number(port);
    if (!Number.isInteger(value) || value < 1024 || value > 65535) throw new Error("端口应为 1024–65535 的整数");
    setStore(await call<Store>("save_settings", { settings: { ...draft, adbPort: value } }));
    notify("设置已保存", "success");
  })}><Save size={16} />保存设置</Button></div>
    <section className="panel"><h2>外观与窗口</h2><div className="form-grid"><Field label="界面主题"><select value={draft.theme} onChange={e => setDraft({ ...draft, theme: e.target.value })}><option value="dark">深色</option><option value="light">浅色</option><option value="system">跟随系统</option></select></Field></div>
      <Toggle label="关闭主窗口时缩到托盘" checked={draft.closeToTray} hint="保持正在运行的音频和投屏；从托盘菜单选择退出才会停止。" onChange={v => setDraft({ ...draft, closeToTray: v })} />
      <Toggle label="登录 Windows 后启动" checked={autostart} disabled={!!busy} hint="此项立即生效，无需保存；建议在安装后的版本中设置。" onChange={v => void run("autostart", async () => { if (v) await enable(); else await disable(); setAutostart(v); setStartupError(""); })} />{startupError && <p className="text-error">无法读取自启状态：{startupError}</p>}</section>
    <section className="panel"><h2>ADB 服务</h2><div className="form-grid"><Field label="本地 ADB server 端口" hint="默认 5037，与 Android Studio 共用。可改为 5038 等端口；不同 server 仍可能争用 USB 设备。"><input value={port} inputMode="numeric" onChange={e => setPort(e.target.value)} /></Field></div><p className="hint">更换端口前请停止全部会话与二维码配对。软件不自动关闭或重启已有 adb server，避免干扰 Android Studio。</p></section>
    <section className="panel"><div className="section-heading"><h2>内置运行环境</h2><Button busy={busy === "runtime"} onClick={() => void run("runtime", async () => { setRuntime(await call<RuntimeInfo>("runtime_info")); })}><Info size={15} />读取版本信息</Button></div>
      <dl className="info-list"><dt>运行时目录</dt><dd><code>{data.runtimeDirectory}</code></dd><dt>配置目录</dt><dd><code>{data.dataDirectory}</code></dd><dt>依赖文件</dt><dd>{data.runtimeMissing.length ? <span className="text-error">缺少 {data.runtimeMissing.join("、")}</span> : "内置文件已找到（仅文件存在性检查）"}</dd></dl>
      {runtime && <pre className="output">{runtime.adbVersion}{"\n\n"}{runtime.scrcpyVersion}</pre>}
      <p className="hint">运行时固定使用随包 scrcpy 与 adb。配对密钥由 adb 保存在 Windows 用户目录；应用不会保存配对码。升级请完整替换匹配版本的运行时，不要只替换单个 DLL。</p></section>
    <section className="panel"><h2>关于 MoConnect</h2><p>0.1.0 · Windows x64 · 基于 scrcpy 5.0.1 的可视化控制台</p><p className="hint">scrcpy / Genymobile、Android Debug Bridge / AOSP，以及 SDL、FFmpeg 等组件的版权与许可归各权利人所有。随包许可见安装目录 runtime/scrcpy。发布前还需完成第三方许可清单审阅。</p><Button variant="danger" onClick={() => setConfirmExit(true)}><Power size={15} />退出并停止会话</Button></section>
    {confirmExit && <Modal title="退出 MoConnect？" onClose={() => setConfirmExit(false)}><p>将停止软件管理的全部投屏与音频会话；不会停止系统共用的 adb server。</p><div className="actions"><Button onClick={() => setConfirmExit(false)}>取消</Button><Button variant="danger" onClick={() => void run("exit", async () => { await call("exit_app"); })}>退出</Button></div></Modal>}
  </>;
}