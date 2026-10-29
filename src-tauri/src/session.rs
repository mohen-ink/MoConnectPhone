use crate::{args, core::Core, model::*};
use rand::Rng;
use std::sync::Arc;
use tauri::AppHandle;
use tokio::{io::{AsyncBufReadExt, AsyncRead, BufReader}, sync::oneshot};

fn friendly(line: &str) -> String {
    if line.contains("Could not find any ADB device") { return "未发现设备，请检查 USB 授权或无线连接".into(); }
    if line.contains("unauthorized") { return "手机尚未授权，请在手机上允许 USB 调试".into(); }
    if line.contains("Audio forwarding disabled") { return format!("音频转发不可用；请检查 Android 版本及应用录音限制。{line}"); }
    if line.contains("Could not open audio device") { return format!("无法打开电脑音频输出设备。{line}"); }
    line.to_string()
}

async fn read_output<R: AsyncRead + Unpin>(output: R, core: Arc<Core>, app: AppHandle, id: String, serial: String, verbosity: String) {
    let mut lines = BufReader::new(output).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let line: String = line.chars().take(6000).collect();
        let level = if line.contains("ERROR:") { "error" } else if line.contains("WARN:") { "warn" }
            else if line.contains("VERBOSE:") { "verbose" } else if line.contains("DEBUG:") { "debug" } else { "info" };
        let message = friendly(&line);
        let changed = {
            let mut sessions = core.sessions.lock().unwrap();
            if let Some(s) = sessions.iter_mut().find(|s| s.id == id) {
                if level == "error" {
                    s.message = message.clone();
                    true
                } else {
                    let ready = if s.audio_only {
                        line.contains("DEBUG: Decoder 'audio':")
                    } else {
                        line.contains("Texture:") || line.contains("DEBUG: Decoder 'video':")
                    };
                    if s.status == "starting" && ready {
                        s.status = "running".into();
                        s.message = if s.audio_only { "音频会话已连接" } else { "投屏会话已连接" }.into();
                        true
                    } else { false }
                }
            } else { false }
        };
        let rank = |value: &str| match value { "verbose" => 0, "debug" => 1, "info" => 2, "warn" => 3, _ => 4 };
        if rank(level) >= rank(&verbosity) { core.log(&app, &id, &serial, level, message); }
        if changed { core.push_sessions(&app); }
    }
}

pub fn start(core: Arc<Core>, app: AppHandle, serial: String, profile: Profile) -> Result<Session, String> {
    if !core.devices.lock().unwrap().iter().any(|d| d.serial == serial && d.status == "device") {
        return Err("设备未连接或未授权，请刷新设备后重试".into());
    }
    let preview = args::build(&profile, &serial)?;
    let port = core.port();
    let mut sessions = core.sessions.lock().unwrap();
    if sessions.iter().any(|s| s.serial == serial && ["starting", "running", "stopping"].contains(&s.status.as_str())) {
        return Err("该设备已有会话，请停止后再启动".into());
    }
    let mut command = core.runtime.command("scrcpy.exe", port)?;
    command.args(&preview.args);
    let mut child = command.spawn().map_err(|e| format!("启动 scrcpy 失败：{e}"))?;
    let id = format!("{:016x}", rand::thread_rng().gen::<u64>());
    let session = Session { id: id.clone(), serial: serial.clone(), profile_name: profile.name,
        audio_only: !profile.video, pid: child.id().unwrap_or(0), started_at: now(), status: "starting".into(),
        message: "正在建立连接…".into(), args: preview.args };
    sessions.push(session.clone());
    if sessions.len() > 100 {
        if let Some(index) = sessions.iter().position(|s| !["starting", "running", "stopping"].contains(&s.status.as_str())) { sessions.remove(index); }
    }
    drop(sessions);
    let (tx, rx) = oneshot::channel();
    core.stops.lock().unwrap().insert(id.clone(), tx);
    core.log(&app, &id, &serial, "info", format!("会话启动：{}", preview.command));
    core.push_sessions(&app);
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let verbosity = profile.verbosity.clone();
    tauri::async_runtime::spawn(async move {
        let out = stdout.map(|pipe| tauri::async_runtime::spawn(read_output(pipe, core.clone(), app.clone(), id.clone(), serial.clone(), verbosity.clone())));
        let err = stderr.map(|pipe| tauri::async_runtime::spawn(read_output(pipe, core.clone(), app.clone(), id.clone(), serial.clone(), verbosity.clone())));
        let (status, stopped) = tokio::select! {
            status = child.wait() => (status, false),
            _ = rx => {
                let _ = child.start_kill();
                (child.wait().await, true)
            }
        };
        if let Some(out) = out { let _ = out.await; }
        if let Some(err) = err { let _ = err.await; }
        let success = stopped || status.as_ref().map(|s| s.success()).unwrap_or(false);
        let message = if stopped { "会话已停止".to_string() }
            else if success { "会话已结束".to_string() }
            else { format!("scrcpy 异常结束：{}", status.map(|s| s.to_string()).unwrap_or_else(|e| e.to_string())) };
        {
            let mut sessions = core.sessions.lock().unwrap();
            if let Some(s) = sessions.iter_mut().find(|s| s.id == id) {
                s.status = if success { "stopped" } else { "error" }.into();
                if success || s.message == "正在建立连接…" { s.message = message.clone(); }
            }
        }
        core.stops.lock().unwrap().remove(&id);
        core.log(&app, &id, &serial, if success { "info" } else { "error" }, message.clone());
        if !success {
            use tauri_plugin_notification::NotificationExt;
            let _ = app.notification().builder().title("MoConnect 会话结束").body(&message).show();
        }
        core.push_sessions(&app);
    });
    Ok(session)
}

pub fn stop(core: &Core, id: &str, app: &AppHandle) -> Result<(), String> {
    let tx = core.stops.lock().unwrap().remove(id).ok_or("会话已停止或不存在")?;
    if let Some(s) = core.sessions.lock().unwrap().iter_mut().find(|s| s.id == id) { s.status = "stopping".into(); }
    let _ = tx.send(());
    core.push_sessions(app);
    Ok(())
}