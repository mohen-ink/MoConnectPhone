import { useEffect, useState } from "react";
import { Copy, Save, Trash2, RotateCcw } from "lucide-react";
import { call, errorText } from "../lib/api";
import type { Notice, Preview, Profile, Store } from "../lib/types";
import { Button, Field, Modal, Toggle, useAction } from "../components/ui";

type TextKey = { [K in keyof Profile]: Profile[K] extends string ? K : never }[keyof Profile];
type BoolKey = { [K in keyof Profile]: Profile[K] extends boolean ? K : never }[keyof Profile];
type InputSpec = { key: TextKey; label: string; hint?: string; choices?: [string, string][]; placeholder?: string };
const groups = ["视频", "音频", "窗口", "控制", "设备行为", "显示器", "其他"] as const;
const editable = (profile: Profile): Profile => ({ ...structuredClone(profile), record: "", recordFormat: "", window: profile.video });
const videoFields: InputSpec[] = [
  { key: "videoSource", label: "画面来源", choices: [["display", "手机屏幕"], ["camera", "摄像头（Android 12+）"]] },
  { key: "videoBitRate", label: "视频码率", placeholder: "8M" },
  { key: "videoCodec", label: "视频编码", choices: ["h264", "h265", "av1", "vp8", "vp9"].map(x => [x, x]) },
  { key: "videoEncoder", label: "编码器名称", hint: "通常留空；可在设备详情中查看支持的编码器。" },
  { key: "videoBuffer", label: "画面缓冲（毫秒）", hint: "默认 80 毫秒，不代表总延迟；增大可改善卡顿，但会增加延迟。" },
  { key: "orientation", label: "画面旋转", choices: [["0", "不旋转"], ["90", "向右 90°"], ["180", "180°"], ["270", "向左 90°"], ["flip0", "镜像"], ["flip90", "镜像 · 90°"], ["flip180", "镜像 · 180°"], ["flip270", "镜像 · 270°"]] },
  { key: "crop", label: "裁剪区域（宽:高:X:Y）", placeholder: "1080:1920:0:0" },
  { key: "cameraId", label: "摄像头 ID", hint: "使用摄像头时需关闭键鼠控制。" },
];
const audioFields: InputSpec[] = [
  { key: "audioSource", label: "声音来源", choices: [["output", "手机声音 · 手机静音"], ["playback", "应用声音 · 手机可同时出声"], ["mic", "麦克风"], ["mic-unprocessed", "麦克风 · 原始"], ["mic-camcorder", "麦克风 · 摄录"], ["mic-voice-recognition", "麦克风 · 语音识别"], ["mic-voice-communication", "麦克风 · 语音通信"], ["voice-call", "通话 · 需设备支持"], ["voice-call-uplink", "通话上行"], ["voice-call-downlink", "通话下行"], ["voice-performance", "演唱 / 混音"]] },
  { key: "audioCodec", label: "音频编码", choices: ["opus", "aac", "flac", "raw"].map(x => [x, x]) },
  { key: "audioBitRate", label: "音频码率", placeholder: "128K" },
  { key: "audioBuffer", label: "声音缓冲（毫秒）", hint: "默认 80 毫秒，不代表总延迟；过低可能导致声音断续。" },
];

export function Profiles({ store, setStore, notify }: { store: Store; setStore: (store: Store) => void; notify: Notice }) {
  const [draft, setDraft] = useState<Profile>(() => editable(store.profiles[0]));
  const [tab, setTab] = useState<(typeof groups)[number]>("视频");
  const [preview, setPreview] = useState<Preview | null>(null);
  const [validation, setValidation] = useState("");
  const [confirm, setConfirm] = useState<"reset" | "delete" | null>(null);
  const { busy, run } = useAction(notify);
  const saved = store.profiles.find(p => p.id === draft.id);
  const dirty = !saved || JSON.stringify(draft) !== JSON.stringify(editable(saved));
  useEffect(() => {
    let current = true;
    const timer = window.setTimeout(() => {
      void call<Preview>("preview_profile", { profile: draft, serial: null })
        .then(p => { if (current) { setPreview(p); setValidation(""); } })
        .catch(e => { if (current) { setValidation(errorText(e)); setPreview(null); } });
    }, 180);
    return () => { current = false; clearTimeout(timer); };
  }, [draft]);
  const set = <K extends keyof Profile>(key: K, value: Profile[K]) => setDraft(p => ({ ...p, [key]: value }));
  const inputs = (fields: InputSpec[]) => <div className="form-grid">{fields.map(f => <Field key={f.key} label={f.label} hint={f.hint}>
    {f.choices ? <select value={draft[f.key]} onChange={e => set(f.key, e.target.value)}>{f.choices.map(([value, label]) => <option key={value} value={value}>{label}</option>)}</select>
      : <input value={draft[f.key]} placeholder={f.placeholder} onChange={e => set(f.key, e.target.value)} />}</Field>)}</div>;
  const toggle = (key: BoolKey, label: string, hint?: string, disabled?: boolean) => <Toggle key={key} checked={draft[key]} label={label} hint={hint} disabled={disabled} onChange={v => set(key, v)} />;
  const switchProfile = (id: string) => {
    if (dirty && !window.confirm("有未保存的修改，要放弃并切换方案吗？")) return;
    const profile = store.profiles.find(p => p.id === id);
    if (profile) setDraft(editable(profile));
  };
  return <>
    <div className="page-heading"><h1>投屏方案</h1><div className="actions"><Button onClick={() => setDraft({ ...structuredClone(draft), id: crypto.randomUUID(), name: `${draft.name} · 副本` })}><Copy size={14} />复制</Button>
      <Button variant="primary" busy={busy === "save"} disabled={!!validation || !!busy || !dirty} onClick={() => void run("save", async () => { const updated = await call<Store>("save_profile", { profile: draft }); setStore(updated); const current = updated.profiles.find(p => p.id === draft.id); if (current) setDraft(editable(current)); notify("方案已保存", "success"); })}><Save size={14} />保存</Button></div></div>
    <div className="profile-layout"><aside className="profile-list"><h3>我的方案</h3>{store.profiles.map(p => <button className={draft.id === p.id ? "active" : ""} onClick={() => switchProfile(p.id)} key={p.id}><span>{p.video ? "投屏" : "声音"}</span><b>{p.name}</b></button>)}
      {!saved && <div className="hint">新方案尚未保存</div>}<Button variant="ghost" onClick={() => setConfirm("reset")}><RotateCcw size={13} />恢复预设</Button></aside>
      <section className="panel profile-editor"><div className="editor-heading"><Field label={`方案名称${dirty ? " · 未保存" : ""}`}><input value={draft.name} onChange={e => set("name", e.target.value)} /></Field><Button variant="ghost" title="删除方案" aria-label="删除方案" disabled={store.profiles.length <= 1 || !saved} onClick={() => setConfirm("delete")}><Trash2 size={15} /></Button></div>
        <Toggle checked={draft.video} label="显示手机画面" onChange={video => setDraft(p => ({ ...p, video, window: video }))} />
        {draft.video && inputs([{ key: "maxSize", label: "清晰度上限", placeholder: "自动", hint: "最长边像素，如 1280、1920。" }, { key: "maxFps", label: "最大帧率", placeholder: "自动" }])}
        {toggle("audio", "播放手机声音")}{toggle("control", "允许键盘和鼠标控制")}
        {validation && <div role="alert" className="banner error">{validation}</div>}
        <details className="technical-details"><summary>更多设置</summary>
          <div className="tabs wrap">{groups.map(g => <button key={g} className={tab === g ? "active" : ""} onClick={() => setTab(g)}>{g}</button>)}</div>
          <div className="editor-section">
            {tab === "视频" && (draft.video ? inputs(videoFields) : <p className="hint">打开“显示手机画面”后可调整视频。</p>)}
            {tab === "音频" && <>{draft.audio ? <><p className="hint">声音转发需要 Android 11 或更新版本，部分应用可能禁止录音。</p>{inputs(audioFields)}<Toggle label="手机同时出声" checked={draft.audioDup} hint="需要应用支持声音捕获。" onChange={v => setDraft(p => ({ ...p, audioDup: v, audioSource: v ? "playback" : p.audioSource }))} />{toggle("requireAudio", "无法获取声音时停止", "关闭后仍会继续显示画面。")}</> : <p className="hint">打开“播放手机声音”后可调整音频。</p>}</>}
            {tab === "窗口" && <>{toggle("alwaysOnTop", "投屏窗口置顶")}{toggle("fullscreen", "投屏时全屏")}{toggle("borderless", "隐藏投屏窗口边框")}{toggle("disableScreensaver", "投屏时不启动电脑屏保")}{inputs([{ key: "windowTitle", label: "投屏窗口标题" }, { key: "windowWidth", label: "投屏窗口宽度", placeholder: "自动" }, { key: "windowHeight", label: "投屏窗口高度", placeholder: "自动" }])}</>}
            {tab === "控制" && <>{inputs([{ key: "keyboard", label: "键盘模式", choices: [["sdk", "兼容模式（SDK）"], ["uhid", "模拟物理键盘（UHID）"], ["aoa", "USB 直连（AOA）"], ["disabled", "关闭"]] }, { key: "mouse", label: "鼠标模式", choices: [["sdk", "兼容模式（SDK）"], ["uhid", "相对鼠标（UHID）"], ["aoa", "USB 直连（AOA）"], ["disabled", "关闭"]] }])}{toggle("clipboard", "同步剪贴板")}{toggle("showTouches", "显示触摸位置")}</>}
            {tab === "设备行为" && <>{toggle("stayAwake", "充电时保持手机唤醒", undefined, !draft.control)}{toggle("turnScreenOff", "投屏时关闭手机屏幕", "仍可通过电脑操作。", !draft.control)}{toggle("powerOffOnClose", "结束投屏后关闭手机屏幕", undefined, !draft.control)}</>}
            {tab === "显示器" && <>{inputs([{ key: "displayId", label: "显示器 ID", placeholder: "默认显示器" }, { key: "newDisplay", label: "新建虚拟显示器", placeholder: "1920x1080/420", hint: "不能与显示器 ID 同时填写。" }, { key: "startApp", label: "启动应用包名", placeholder: "com.example.app" }])}<p className="hint">可在设备详情中查看显示器与应用信息。</p></>}
            {tab === "其他" && <>{inputs([{ key: "timeLimit", label: "自动结束时间（秒）", placeholder: "不限制" }, { key: "verbosity", label: "日志详细程度", choices: [["verbose", "最详细"], ["debug", "调试"], ["info", "一般"], ["warn", "警告"], ["error", "错误"]] }])}<Field label="附加参数（每行一个）" hint="仅支持 scrcpy 长参数，不支持 shell 命令。设备与录制参数由软件管理。"><textarea rows={5} value={draft.extraArgs.join("\n")} onChange={e => set("extraArgs", e.target.value.split("\n").filter(v => v.trim()).map(v => v.trim()))} placeholder={"--print-fps\n--hwdec=d3d11va"} spellCheck={false} /></Field></>}
          </div>
          <details className="technical-details"><summary>查看启动命令</summary><div className="command-preview"><div className="section-heading"><b>命令预览</b><Button variant="ghost" disabled={!preview} onClick={() => void run("copy", async () => { if (preview) { await navigator.clipboard.writeText(preview.command); notify("命令已复制", "success"); } })}><Copy size={13} />复制</Button></div><code>{preview?.command ?? "正在生成…"}</code></div></details>
        </details>
      </section>
    </div>
    {confirm && <Modal title={confirm === "delete" ? "删除这个方案？" : "恢复默认方案？"} onClose={() => setConfirm(null)}><p>{confirm === "delete" ? `将删除“${draft.name}”，此操作无法撤销。` : "将移除所有自定义方案，恢复四个默认方案。此操作无法撤销。"}</p><div className="actions"><Button onClick={() => setConfirm(null)}>取消</Button><Button variant="danger" busy={!!busy} onClick={() => void run("confirm", async () => { const updated = await call<Store>(confirm === "delete" ? "delete_profile" : "reset_profiles", confirm === "delete" ? { id: draft.id } : undefined); setStore(updated); setDraft(editable(updated.profiles[0])); setConfirm(null); })}>{confirm === "delete" ? "删除" : "恢复默认"}</Button></div></Modal>}
  </>;
}