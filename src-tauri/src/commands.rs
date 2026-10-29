use crate::{adb, args, core::Core, model::*, pairing, runtime::RuntimeInfo, session};
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

type Shared<'a> = State<'a, Arc<Core>>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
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
        store: core.store.lock().unwrap().clone(), devices: core.devices.lock().unwrap().clone(),
        sessions: core.sessions.lock().unwrap().clone(), logs: core.logs.lock().unwrap().iter().cloned().collect(),
        device_error: core.device_error.lock().unwrap().clone(), runtime_directory: core.runtime.dir.display().to_string(),
        runtime_missing: core.runtime.missing.clone(), data_directory: core.data_dir.display().to_string(),
    }
}

#[tauri::command]
pub async fn runtime_info(core: Shared<'_>) -> Result<RuntimeInfo, String> {
    let adb_version = adb::run(&core, vec!["version".into()], 8).await?;
    let scrcpy_version = core.runtime.run("scrcpy.exe", &["--version".into()], core.port(), 8, None).await?;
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
pub fn save_settings(core: Shared<'_>, settings: Settings) -> Result<Store, String> {
    if settings.adb_port < 1024 { return Err("ADB 端口须在 1024–65535 之间".into()); }
    if !["dark", "light", "system"].contains(&settings.theme.as_str()) { return Err("主题设置无效".into()); }
    if settings.adb_port != core.port() && !core.stops.lock().unwrap().is_empty() { return Err("更换 ADB 端口前请先停止所有会话".into()); }
    if settings.adb_port != core.port() && !core.pairing.lock().unwrap().is_empty() { return Err("更换 ADB 端口前请先取消二维码配对".into()); }
    core.save(|s| s.settings = settings)
}

#[tauri::command]
pub fn preview_profile(profile: Profile, serial: Option<String>) -> Result<args::Preview, String> { args::build(&profile, serial.as_deref().unwrap_or("<device-serial>")) }

#[tauri::command]
pub async fn start_session(core: Shared<'_>, serial: String, profile: Profile, app: AppHandle) -> Result<Session, String> {
    session::start(core.inner().clone(), app, serial, profile)
}

#[tauri::command]
pub fn stop_session(core: Shared<'_>, id: String, app: AppHandle) -> Result<(), String> { session::stop(&core, &id, &app) }

#[tauri::command]
pub fn stop_all_sessions(core: Shared<'_>) {
    for (_, tx) in core.stops.lock().unwrap().drain() { let _ = tx.send(()); }
}

#[tauri::command]
pub async fn query_device(core: Shared<'_>, serial: String, kind: String) -> Result<String, String> {
    let flag = match kind.as_str() {
        "encoders" => "--list-encoders", "displays" => "--list-displays", "apps" => "--list-apps", "cameras" => "--list-cameras",
        _ => return Err("不支持的设备信息类型".into()),
    };
    if serial.starts_with('-') || serial.is_empty() { return Err("设备序列号无效".into()); }
    core.runtime.run("scrcpy.exe", &["--serial".into(), serial, flag.into(), "--pause-on-exit=false".into()], core.port(), 40, None).await
}

#[tauri::command]
pub fn clear_logs(core: Shared<'_>) { core.logs.lock().unwrap().clear(); }

#[tauri::command]
pub async fn export_logs(core: Shared<'_>, path: String) -> Result<(), String> {
    let text = core.logs.lock().unwrap().iter().map(|l| format!("{} [{}] [{}] {}", l.timestamp, l.level, l.serial, l.message)).collect::<Vec<_>>().join("\r\n");
    tokio::fs::write(path, text).await.map_err(|e| format!("日志导出失败：{e}"))
}

pub fn shutdown(app: AppHandle) {
    app.state::<Arc<Core>>().stop_all();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        app.exit(0);
    });
}

#[tauri::command]
pub fn exit_app(app: AppHandle) { shutdown(app); }