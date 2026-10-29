import { useEffect, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { Copy, Save, Trash2, RotateCcw, FolderOpen } from "lucide-react";
import { call, errorText } from "../lib/api";
import type { Notice, Preview, Profile, Store } from "../lib/types";
import { Button, Field, Modal, Toggle, useAction } from "../components/ui";

type TextKey = { [K in keyof Profile]: Profile[K] extends string ? K : never }[keyof Profile];
type BoolKey = { [K in keyof Profile]: Profile[K] extends boolean ? K : never }[keyof Profile];
type InputSpec = { key: TextKey; label: string; hint?: string; choices?: [string, string][]; placeholder?: string };
const groups = ["视频", "音频", "窗口", "控制", "设备行为", "显示器", "录制", "高级"] as const;
const videoFields: InputSpec[] = [
  { key: "videoSource", label: "视频来源", choices: [["display", "手机屏幕"], ["camera", "摄像头（Android 12+）"]] },
  { key: "maxSize", label: "分辨率上限（最长边）", placeholder: "留空跟随原始分辨率", hint: "例如 1280、1920" },
  { key: "maxFps", label: "最大帧率", placeholder: "留空不限制" },
  { key: "videoBitRate", label: "视频码率", placeholder: "8M" },
  { key: "videoCodec", label: "视频编码", choices: ["h264", "h265", "av1", "vp8", "vp9"].map(x => [x, x]) },
  { key: "videoEncoder", label: "编码器名称", hint: "可在设备信息中读取编码器列表；留空自动选择。" },
  { key: "videoBuffer", label: "视频缓冲（ms）", hint: "0 为不额外缓冲；提高会增加延迟。" },
  { key: "orientation", label: "画面方向", choices: ["0", "90", "180", "270", "flip0", "flip90", "flip180", "flip270"].map(x => [x, x]) },
  { key: "crop", label: "裁剪 宽:高:X:Y", placeholder: "1080:1920:0:0" },
  { key: "cameraId", label: "摄像头 ID", hint: "摄像头模式请关闭设备控制；ID 从设备信息获取。" },
];
const audioFields: InputSpec[] = [
  { key: "audioSource", label: "音频来源", choices: [["output", "整体输出 · 手机静音"], ["playback", "应用播放 · 可同时出声"], ["mic", "麦克风"], ["mic-unprocessed", "麦克风 · 原始"], ["mic-camcorder", "麦克风 · 摄录"], ["mic-voice-recognition", "麦克风 · 语音识别"], ["mic-voice-communication", "麦克风 · 语音通信"], ["voice-call", "通话 · 依设备权限"], ["voice-call-uplink", "通话上行"], ["voice-call-downlink", "通话下行"], ["voice-performance", "演唱 / 混音"]] },
  { key: "audioCodec", label: "音频编码", choices: ["opus", "aac", "flac", "raw"].map(x => [x, x]) },
  { key: "audioBitRate", label: "音频码率", placeholder: "128K" },
  { key: "audioBuffer", label: "音频缓冲（ms）", hint: "默认 50；太小可能导致断续。" },
];
const windowFields: InputSpec[] = [
  { key: "windowTitle", label: "窗口标题" }, { key: "windowWidth", label: "窗口宽度", placeholder: "自动" },
  { key: "windowHeight", label: "窗口高度", placeholder: "自动" },
];
const displayFields: InputSpec[] = [
  { key: "displayId", label: "已有显示器 ID", hint: "留空使用默认显示器；不能与新建显示器同时填写。" },
  { key: "newDisplay", label: "新建虚拟显示器", placeholder: "1920x1080/420", hint: "格式 宽x高/DPI；具体支持取决于 Android 版本。" },
  { key: "startApp", label: "启动应用包名", placeholder: "com.example.app" },
];

export function Profiles({ store, setStore, notify }: { store: Store; setStore: (store: Store) => void; notify: Notice }) {
  const [draft, setDraft] = useState<Profile>(() => structuredClone(store.profiles[0]));
  const [tab, setTab] = useState<(typeof groups)[number]>("视频");
  const [preview, setPreview] = useState<Preview | null>(null);
  const [validation, setValidation] = useState("");
  const [confirm, setConfirm] = useState<"reset" | "delete" | null>(null);
  const { busy, run } = useAction(notify);
  const dirty = JSON.stringify(draft) !== JSON.stringify(store.profiles.find(p => p.id === draft.id));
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
    if (dirty && !window.confirm("当前方案有未保存的修改，切换将放弃修改。是否继续？")) return;
    const profile = store.profiles.find(p => p.id === id);
    if (profile) setDraft(structuredClone(profile));
  };
  return <>
    <div className="page-heading"><div><p className="eyebrow">MIRRORING PROFILES</p><h1>投屏方案</h1><p>把画质、声音和交互，调成你习惯的样子。</p></div>
      <div className="actions"><Button onClick={() => { setDraft({ ...structuredClone(draft), id: crypto.randomUUID(), name: `${draft.name} · 副本` }); }}><Copy size={16} />复制方案</Button>
        <Button variant="primary" busy={busy === "save"} disabled={!!validation || !!busy} onClick={() => void run("save", async () => { setStore(await call<Store>("save_profile", { profile: draft })); notify("方案已保存", "success"); })}><Save size={16} />保存方案</Button></div></div>
    <div className="profile-layout"><aside className="profile-list"><h3>我的方案</h3>{store.profiles.map(p => <button className={draft.id === p.id ? "active" : ""} onClick={() => switchProfile(p.id)} key={p.id}><span>{p.video ? "投屏" : "音频"}</span><b>{p.name}</b></button>)}
      {!store.profiles.some(p => p.id === draft.id) && <div className="hint">新方案尚未保存</div>}<Button variant="ghost" onClick={() => setConfirm("reset")}><RotateCcw size={15} />恢复全部预设</Button></aside>
    <section className="panel profile-editor"><div className="editor-heading"><Field label={`方案名称${dirty ? " · 未保存" : ""}`}><input value={draft.name} onChange={e => set("name", e.target.value)} /></Field><Button variant="danger" disabled={store.profiles.length <= 1 || !store.profiles.some(p => p.id === draft.id)} onClick={() => setConfirm("delete")}><Trash2 size={16} />删除</Button></div>
      <div className="tabs wrap">{groups.map(g => <button key={g} className={tab === g ? "active" : ""} onClick={() => setTab(g)}>{g}</button>)}</div>
      <div className="editor-section">
        {tab === "视频" && <>{toggle("video", "启用视频", "纯音频模式关闭此项；声音转发与画面独立。")}{draft.video && inputs(videoFields)}</>}
        {tab === "音频" && <><div className="banner">音频转发需要 Android 11+。应用可能限制声音捕获；通话和麦克风等来源支持因机型而异。</div>{toggle("audio", "启用声音转发")}{draft.audio && <>{inputs(audioFields)}<Toggle label="手机同时出声" checked={draft.audioDup} hint="使用 playback 来源；部分应用可拒绝捕获。" onChange={v => setDraft(p => ({ ...p, audioDup: v, audioSource: v ? "playback" : p.audioSource }))} />{toggle("requireAudio", "必须成功转发音频", "音频失败时结束会话，而不是静默继续。")}</>}</>}
        {tab === "窗口" && <>{toggle("window", "显示投屏窗口", "关闭视频时始终不显示窗口。隐藏视频窗口时需填写录制路径。", !draft.video)}{draft.video && draft.window && <>{toggle("alwaysOnTop", "窗口置顶")}{toggle("fullscreen", "全屏启动")}{toggle("borderless", "无边框窗口")}{toggle("disableScreensaver", "会话中禁用电脑屏保")}{inputs(windowFields)}</>}</>}
        {tab === "控制" && <>{toggle("control", "允许键盘鼠标控制", "摄像头模式需关闭。关闭后仅显示画面 / 接收声音。")}{draft.control && <>{inputs([{ key: "keyboard", label: "键盘模式", choices: [["sdk", "SDK 注入"], ["uhid", "UHID 物理键盘"], ["aoa", "AOA · 仅 USB"], ["disabled", "禁用"]] }, { key: "mouse", label: "鼠标模式", choices: [["sdk", "SDK 注入"], ["uhid", "UHID 相对鼠标"], ["aoa", "AOA · 仅 USB"], ["disabled", "禁用"]] }])}{toggle("clipboard", "同步剪贴板")}{toggle("showTouches", "显示触摸反馈")}</>}</>}
        {tab === "设备行为" && <>{toggle("stayAwake", "充电时保持唤醒", "需要启用设备控制。", !draft.control)}{toggle("turnScreenOff", "投屏时关闭手机屏幕", "仍可通过电脑操作；需要设备控制。", !draft.control)}{toggle("powerOffOnClose", "会话结束后关闭手机屏幕", "需要设备控制。", !draft.control)}</>}
        {tab === "显示器" && <>{inputs(displayFields)}<p className="hint">显示器 ID、编码器名称和应用包名可在设备页的“设备信息”中读取。</p></>}
        {tab === "录制" && <><Field label="录制文件" hint="留空关闭录制；现有文件可能被覆盖，请选择新文件。"><div className="input-action"><input value={draft.record} onChange={e => set("record", e.target.value)} placeholder="D:\\Recordings\\phone.mp4" /><Button onClick={() => void run("path", async () => { const path = await save({ defaultPath: draft.record || "phone.mp4", filters: [{ name: "媒体文件", extensions: ["mp4", "mkv", "m4a", "opus", "wav", "flac"] }] }); if (path) set("record", path); })}><FolderOpen size={16} /></Button></div></Field>{inputs([{ key: "recordFormat", label: "录制格式", choices: [["", "根据扩展名自动选择"], ...["mp4", "mkv", "m4a", "mka", "opus", "aac", "flac", "wav"].map(x => [x, x] as [string, string])] }, { key: "timeLimit", label: "会话时长上限（秒）", placeholder: "留空不限制" }])}</>}
        {tab === "高级" && <>{inputs([{ key: "verbosity", label: "日志级别", choices: ["verbose", "debug", "info", "warn", "error"].map(x => [x, x]) }])}<Field label="附加参数（每行一个）" hint="仅支持 --长参数 或 --参数=值。不支持 shell 命令，也不允许覆盖设备选择等保留参数。"><textarea rows={7} value={draft.extraArgs.join("\n")} onChange={e => set("extraArgs", e.target.value.split("\n").filter(v => v.trim()).map(v => v.trim()))} placeholder={"--print-fps\n--hwdec=d3d11va"} spellCheck={false} /></Field></>}
      </div>
      <div className="command-preview"><div className="section-heading"><b>命令预览</b><Button variant="ghost" disabled={!preview} onClick={() => void run("copy", async () => { if (preview) { await navigator.clipboard.writeText(preview.command); notify("命令已复制", "success"); } })}><Copy size={14} />复制</Button></div>{validation ? <p className="text-error">{validation}</p> : <code>{preview?.command ?? "正在生成…"}</code>}<small>实际启动会替换设备序列号；程序始终使用随包 scrcpy。</small></div>
    </section></div>
    {confirm && <Modal title={confirm === "delete" ? "删除当前方案？" : "恢复全部预设？"} onClose={() => setConfirm(null)}><p>{confirm === "delete" ? `将删除“${draft.name}”，此操作无法撤销。` : "将删除所有自定义方案，并恢复四个内置方案。此操作无法撤销。"}</p><div className="actions"><Button onClick={() => setConfirm(null)}>取消</Button><Button variant="danger" busy={!!busy} onClick={() => void run("confirm", async () => { const updated = await call<Store>(confirm === "delete" ? "delete_profile" : "reset_profiles", confirm === "delete" ? { id: draft.id } : undefined); setStore(updated); setDraft(structuredClone(updated.profiles[0])); setConfirm(null); })}>确认{confirm === "delete" ? "删除" : "恢复"}</Button></div></Modal>}
  </>;
}