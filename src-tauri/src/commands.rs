use crate::{adb, args, core::Core, model::*, pairing, runtime::{RuntimeInfo, SCRCPY_BIN}, session};
use crate::updater::{self, UpdateInfo};
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

type Shared<'a> = State<'a, Arc<Core>>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub app_version: String,
    pub system_proxy: Option<String>,
    store: Store,
    devices: Vec<Device>,
    sessions: Vec<Session>,
    logs: Vec<LogEntry>,
    device_error: Option<String>,
    runtime_directory: String,
    runtime_missing: Vec<String>,
    data_directory: String,
}

#[tauri::command]
pub fn snapshot(core: Shared<'_>) -> Snapshot {
    Snapshot {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        system_proxy: updater::detect_system_proxy(),
        store: core.store.lock().unwrap().clone(), devices: core.devices.lock().unwrap().clone(),
        sessions: core.sessions.lock().unwrap().clone(), logs: core.logs.lock().unwrap().iter().cloned().collect(),
        device_error: core.device_error.lock().unwrap().clone(), runtime_directory: core.runtime.dir.display().to_string(),
        runtime_missing: core.runtime.missing.clone(), data_directory: core.data_dir.display().to_string(),
    }
}

#[tauri::command]
pub async fn runtime_info(core: Shared<'_>) -> Result<RuntimeInfo, String> {
    let adb_version = adb::run(&core, vec!["version".into()], 8).await?;
    let scrcpy_version = core.runtime.run(SCRCPY_BIN, &["--version".into()], core.port(), 8, None).await?;
    Ok(RuntimeInfo { directory: core.runtime.dir.display().to_string(), missing: core.runtime.missing.clone(),
        adb_version, scrcpy_version, data_directory: core.data_dir.display().to_string() })
}

#[tauri::command]
pub async fn refresh_devices(core: Shared<'_>, app: AppHandle) -> Result<Vec<Device>, String> { adb::refresh(&core, &app).await }

#[tauri::command]
pub async fn connect_device(core: Shared<'_>, address: String, app: AppHandle) -> Result<String, String> {
    let text = adb::connect(&core, &address).await?;
    let _ = adb::refresh(&core, &app).await;
    Ok(text)
}

#[tauri::command]
pub async fn disconnect_device(core: Shared<'_>, serial: String, app: AppHandle) -> Result<String, String> {
    let wireless = core.devices.lock().unwrap().iter().any(|d| d.serial == serial && d.connection == "Wi-Fi");
    if !wireless { return Err("USB 设备请直接拔线；此操作只断开无线连接".into()); }
    let text = adb::run(&core, vec!["disconnect".into(), serial], 10).await?;
    let _ = adb::refresh(&core, &app).await;
    Ok(text)
}

#[tauri::command]
pub async fn pair_device(core: Shared<'_>, address: String, code: String, connection: Option<String>, app: AppHandle) -> Result<adb::PairResult, String> {
    let result = adb::pair(&core, &address, code, connection).await?;
    let _ = adb::refresh(&core, &app).await;
    Ok(result)
}

#[tauri::command]
pub async fn begin_pairing(core: Shared<'_>, app: AppHandle) -> Result<PairTicket, String> { pairing::begin(core.inner().clone(), app).await }

#[tauri::command]
pub fn pairing_progress(core: Shared<'_>, id: String) -> Option<PairProgress> { core.pair_progress.lock().unwrap().get(&id).cloned() }

#[tauri::command]
pub fn cancel_pairing(core: Shared<'_>, id: String) {
    if let Some(tx) = core.pairing.lock().unwrap().remove(&id) { let _ = tx.send(()); }
}

#[tauri::command]
pub async fn mdns_services(core: Shared<'_>) -> Result<Vec<MdnsService>, String> { adb::mdns(&core).await }

#[tauri::command]
pub async fn usb_to_wifi(core: Shared<'_>, serial: String, app: AppHandle) -> Result<String, String> {
    let text = adb::usb_to_wifi(&core, &serial).await?;
    let _ = adb::refresh(&core, &app).await;
    Ok(text)
}

#[tauri::command]
pub fn save_profile(core: Shared<'_>, profile: Profile) -> Result<Store, String> {
    args::build(&profile, "preview-device")?;
    if profile.id.is_empty() || profile.id.len() > 80 { return Err("方案 ID 无效".into()); }
    core.save(|store| {
        if let Some(p) = store.profiles.iter_mut().find(|p| p.id == profile.id) { *p = profile; }
        else { store.profiles.push(profile); }
    })
}

#[tauri::command]
pub fn delete_profile(core: Shared<'_>, id: String) -> Result<Store, String> {
    if core.store.lock().unwrap().profiles.len() <= 1 { return Err("至少保留一个方案".into()); }
    core.save(|s| s.profiles.retain(|p| p.id != id))
}

#[tauri::command]
pub fn reset_profiles(core: Shared<'_>) -> Result<Store, String> { core.save(|s| s.profiles = presets()) }

#[tauri::command]
pub fn forget_device(core: Shared<'_>, address: String) -> Result<Store, String> { core.save(|s| s.history.retain(|d| d.address != address)) }

#[tauri::command]
pub fn save_settings(core: Shared<'_>, mut settings: Settings) -> Result<Store, String> {
    settings.update_proxy = updater::validate_proxy(&settings.update_proxy_mode, &settings.update_proxy)?.to_owned();
    if settings.adb_port < 1024 { return Err("ADB 端口须在 1024–65535 之间".into()); }
    if !["dark", "light", "system"].contains(&settings.theme.as_str()) { return Err("主题设置无效".into()); }
    if settings.adb_port != core.port() && !core.stops.lock().unwrap().is_empty() { return Err("更换 ADB 端口前请先停止所有会话".into()); }
    if settings.adb_port != core.port() && !core.pairing.lock().unwrap().is_empty() { return Err("更换 ADB 端口前请先取消二维码配对".into()); }
    core.save(|s| s.settings = settings)
}

#[tauri::command]
pub async fn test_update_proxy(mode: String, proxy: String) -> Result<u64, String> {
    updater::test_proxy(&mode, &proxy).await
}

#[tauri::command]
pub async fn check_update(core: Shared<'_>, mode: String, proxy: String) -> Result<UpdateInfo, String> {
    let info = updater::check(&mode, &proxy).await?;
    *core.pending_update.lock().unwrap() = Some(info.clone());
    Ok(info)
}

#[tauri::command]
pub async fn install_update(core: Shared<'_>, app: AppHandle, version: String, mode: String, proxy: String) -> Result<(), String> {
    // 安装链接与校验清单只使用后端从本仓库获取的结果。
    let info = core.pending_update.lock().unwrap().as_ref()
        .filter(|info| info.has_update && info.latest_version == version)
        .cloned().ok_or("请重新检查更新")?;
    updater::install(core.inner().clone(), app, info, &mode, &proxy).await
}

#[tauri::command]
pub fn preview_profile(profile: Profile, serial: Option<String>) -> Result<args::Preview, String> { args::build(&profile, serial.as_deref().unwrap_or("<device-serial>")) }

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingOptions {
    path: String,
    include_audio: bool,
}

#[tauri::command]
pub async fn start_session(core: Shared<'_>, serial: String, mut profile: Profile, recording: Option<RecordingOptions>, app: AppHandle) -> Result<Session, String> {
    profile.record.clear();
    profile.record_format.clear();
    profile.window = profile.video;
    if let Some(recording) = recording {
        if !profile.video { return Err("请先选择带画面的投屏方案，再开始投屏并录制".into()); }
        let extension = std::path::Path::new(&recording.path).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if !["mp4", "mkv"].contains(&extension.as_str()) { return Err("请选择 mp4 或 mkv 录像文件".into()); }
        profile.record = recording.path;
        profile.record_format = extension.clone();
        profile.audio = recording.include_audio;
        profile.require_audio = recording.include_audio;
        if !recording.include_audio { profile.audio_dup = false; }
        if extension == "mp4" {
            profile.video_codec = "h264".into();
            profile.video_encoder.clear();
            profile.audio_codec = "aac".into();
        }
    }
    session::start(core.inner().clone(), app, serial, profile)
}

#[tauri::command]
pub fn recording_directory(core: Shared<'_>, app: AppHandle) -> Result<String, String> {
    let saved = core.store.lock().unwrap().settings.recording_directory.clone();
    let directory = if !saved.is_empty() && std::path::Path::new(&saved).is_dir() { std::path::PathBuf::from(saved) }
        else { app.path().video_dir().map_err(|e| format!("无法获取视频文件夹：{e}"))?.join("MoConnect") };
    std::fs::create_dir_all(&directory).map_err(|e| format!("无法创建录制文件夹，请检查访问权限：{e}"))?;
    Ok(directory.display().to_string())
}

#[tauri::command]
pub async fn reveal_recording(core: Shared<'_>, id: String) -> Result<(), String> {
    let saved = core.store.lock().unwrap().recordings.iter().find(|r| r.id == id).map(|r| r.path.clone());
    let path = saved.or_else(|| core.sessions.lock().unwrap().iter().find(|s| s.id == id && s.recording_state.as_deref() == Some("saved")).and_then(|s| s.record_path.clone())).ok_or("没有找到这条录制记录")?;
    if !std::path::Path::new(&path).is_file() { return Err("文件可能已移动或删除，请到原保存位置查找".into()); }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer.exe").arg(format!("/select,{path}")).creation_flags(0x08000000).spawn().map_err(|e| format!("无法打开文件夹：{e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg("-R").arg(&path).spawn().map_err(|e| format!("无法在访达中显示文件：{e}"))?;
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    { return Err("当前系统暂不支持定位文件".into()); }
    Ok(())
}

#[tauri::command]
pub async fn third_party_licenses(core: Shared<'_>) -> Result<String, String> {
    for name in ["LICENSE.txt", "LICENSE"] {
        let path = core.runtime.dir.join(name);
        if path.is_file() {
            return tokio::fs::read_to_string(path).await.map_err(|e| format!("无法读取许可文件：{e}"));
        }
    }
    Err("未找到内置许可文件".into())
}

#[tauri::command]
pub fn stop_session(core: Shared<'_>, id: String, app: AppHandle) -> Result<(), String> { session::stop(&core, &id, &app) }

#[tauri::command]
pub fn stop_all_sessions(core: Shared<'_>, app: AppHandle) {
    let ids: Vec<_> = core.stops.lock().unwrap().keys().cloned().collect();
    for id in ids { let _ = session::stop(&core, &id, &app); }
}

#[tauri::command]
pub async fn query_device(core: Shared<'_>, serial: String, kind: String) -> Result<String, String> {
    let flag = match kind.as_str() {
        "encoders" => "--list-encoders", "displays" => "--list-displays", "apps" => "--list-apps", "cameras" => "--list-cameras",
        _ => return Err("不支持的设备信息类型".into()),
    };
    if serial.starts_with('-') || serial.is_empty() { return Err("设备序列号无效".into()); }
    core.runtime.run(SCRCPY_BIN, &["--serial".into(), serial, flag.into(), "--pause-on-exit=false".into()], core.port(), 40, None).await
}

#[tauri::command]
pub fn clear_logs(core: Shared<'_>) { core.logs.lock().unwrap().clear(); }

#[tauri::command]
pub async fn export_logs(core: Shared<'_>, path: String) -> Result<(), String> {
    let sep = if cfg!(windows) { "\r\n" } else { "\n" };
    let text = core.logs.lock().unwrap().iter().map(|l| format!("{} [{}] [{}] {}", l.timestamp, l.level, l.serial, l.message)).collect::<Vec<_>>().join(sep);
    tokio::fs::write(path, text).await.map_err(|e| format!("日志导出失败：{e}"))
}

pub fn shutdown(app: AppHandle) {
    let core = app.state::<Arc<Core>>().inner().clone();
    if core.shutting_down.swap(true, std::sync::atomic::Ordering::SeqCst) { return; }
    core.stop_all();
    tauri::async_runtime::spawn(async move {
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(20);
        while core.sessions.lock().unwrap().iter().any(|s| ["starting", "running", "stopping"].contains(&s.status.as_str())) {
            if tokio::time::Instant::now() >= deadline { break; }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        let _ = tokio::task::spawn_blocking({
            let c = core.clone();
            move || c.cleanup_owned_adb()
        }).await;
        app.exit(0);
    });
}

#[tauri::command]
pub fn exit_app(app: AppHandle) { shutdown(app); }
