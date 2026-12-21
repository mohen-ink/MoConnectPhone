use crate::{args, core::Core, model::*, process, runtime::SCRCPY_BIN};
use rand::Rng;
use std::{path::Path, sync::{atomic::Ordering, Arc}, time::Duration};
use tauri::{AppHandle, Emitter};
use tokio::{io::{AsyncBufReadExt, AsyncRead, BufReader}, sync::oneshot};

fn friendly(line: &str) -> String {
    if line.contains("Could not find any ADB device") { return "未发现手机，请检查数据线或无线连接".into(); }
    if line.contains("unauthorized") { return "请解锁手机，在弹窗中允许 USB 调试".into(); }
    if line.contains("Audio forwarding disabled") { return format!("无法获取手机声音，请检查系统版本或应用限制。{line}"); }
    if line.contains("Could not open audio device") { return format!("无法使用电脑的音频输出设备。{line}"); }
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
                if level == "error" { s.message = message.clone(); true }
                else if s.record_path.is_some() && line.contains("Recording complete") {
                    s.recording_state = Some("finalizing".into());
                    s.message = "正在保存文件…".into(); true
                } else {
                    let ready = if s.record_path.is_some() { line.contains("Recording started") }
                        else if s.audio_only { line.contains("DEBUG: Decoder 'audio':") }
                        else { line.contains("Texture:") || line.contains("DEBUG: Decoder 'video':") };
                    if s.status == "starting" && ready {
                        s.status = "running".into();
                        if s.record_path.is_some() { s.recording_state = Some("recording".into()); }
                        s.message = if s.record_path.is_some() { "正在录制" } else if s.audio_only { "正在播放手机声音" } else { "正在投屏" }.into(); true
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
    if core.shutting_down.load(Ordering::SeqCst) { return Err("软件正在退出，请稍候".into()); }
    let device_name = core.devices.lock().unwrap().iter().find(|d| d.serial == serial && d.status == "device")
        .map(|d| d.model.clone()).ok_or("手机尚未连接或授权，请检查连接后重试")?;
    let preview = args::build(&profile, &serial)?;
    let recording = !profile.record.is_empty();
    let mut sessions = core.sessions.lock().unwrap();
    if sessions.iter().any(|s| s.serial == serial && ["starting", "running", "stopping"].contains(&s.status.as_str())) {
        return Err("这台手机正在使用中，请先结束当前任务，再选择投屏或投屏并录制".into());
    }
    let mut command = core.runtime.command(SCRCPY_BIN, core.port())?;
    command.args(&preview.args);
    let path = if recording { Some(Path::new(&profile.record)) } else { None };
    if let Some(path) = path {
        if !path.is_absolute() || !path.parent().is_some_and(Path::is_dir) { return Err("请选择有效的保存文件夹".into()); }
        std::fs::OpenOptions::new().write(true).create_new(true).open(path)
            .map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { "同名文件已存在，请换一个文件名，避免覆盖之前的录制".into() } else { format!("无法创建录制文件，请检查保存位置：{e}") })?;
    }
    let mut child = match process::spawn(&mut command) {
        Ok(child) => child,
        Err(e) => {
            if let Some(path) = path { let _ = std::fs::remove_file(path); }
            return Err(format!("无法开始，请稍后重试：{e}"));
        }
    };
    let id = format!("{:016x}", rand::thread_rng().gen::<u64>());
    let session = Session { id: id.clone(), serial: serial.clone(), profile_name: profile.name,
        audio_only: !profile.video, pid: child.id().unwrap_or(0), started_at: now(), status: "starting".into(),
        message: if recording { "正在准备录制…" } else { "正在连接…" }.into(), args: preview.args,
        record_path: recording.then(|| profile.record.clone()), recording_state: recording.then(|| "starting".into()), ended_at: None };
    sessions.push(session.clone());
    if sessions.len() > 100 {
        if let Some(index) = sessions.iter().position(|s| !["starting", "running", "stopping"].contains(&s.status.as_str())) { sessions.remove(index); }
    }
    drop(sessions);
    let (tx, rx) = oneshot::channel();
    core.stops.lock().unwrap().insert(id.clone(), tx);
    core.log(&app, &id, &serial, "info", format!("启动：{}", preview.command));
    core.push_sessions(&app);
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let verbosity = profile.verbosity.clone();
    tauri::async_runtime::spawn(async move {
        let out = stdout.map(|pipe| tauri::async_runtime::spawn(read_output(pipe, core.clone(), app.clone(), id.clone(), serial.clone(), verbosity.clone())));
        let err = stderr.map(|pipe| tauri::async_runtime::spawn(read_output(pipe, core.clone(), app.clone(), id.clone(), serial.clone(), verbosity.clone())));
        let mut forced = false;
        let mut stopped = false;
        let status = tokio::select! {
            status = child.wait() => status,
            _ = rx => {
                stopped = true;
                if let Some(s) = core.sessions.lock().unwrap().iter_mut().find(|s| s.id == id) {
                    s.status = "stopping".into();
                    if recording { s.message = "正在结束录制并保存…".into(); }
                }
                core.push_sessions(&app);
                if recording {
                    let deadline = tokio::time::sleep(Duration::from_secs(8));
                    tokio::pin!(deadline);
                    #[cfg(windows)]
                    {
                        let mut retry = tokio::time::interval(Duration::from_millis(80));
                        loop {
                            tokio::select! {
                                status = child.wait() => break status,
                                _ = retry.tick() => {
                                    if let Some(pid) = child.id() { let _ = process::request_close(pid); }
                                }
                                _ = &mut deadline => {
                                    forced = true;
                                    let _ = child.start_kill();
                                    break child.wait().await;
                                }
                            }
                        }
                    }
                    #[cfg(not(windows))]
                    {
                        if let Some(pid) = child.id() { let _ = process::request_close(pid); }
                        tokio::select! {
                            status = child.wait() => status,
                            _ = &mut deadline => {
                                forced = true;
                                let _ = child.start_kill();
                                child.wait().await
                            }
                        }
                    }
                } else {
                    let _ = child.start_kill();
                    child.wait().await
                }
            }
        };
        if let Some(out) = out { let _ = out.await; }
        if let Some(err) = err { let _ = err.await; }
        let process_ok = !forced && ((stopped && !recording && status.is_ok()) || status.as_ref().map(|s| s.success()).unwrap_or(false));
        let finished_at = now();
        let complete = core.sessions.lock().unwrap().iter().find(|s| s.id == id).is_some_and(|s| s.recording_state.as_deref() == Some("finalizing"));
        let file_ok = recording && std::fs::metadata(&profile.record).map(|m| m.is_file() && m.len() > 0).unwrap_or(false);
        let success = process_ok && (!recording || (complete && file_ok));
        let message = if recording && success { "录制已保存".to_string() }
            else if recording { "录制未能完整保存，请检查手机连接、磁盘空间和日志".to_string() }
            else if success { "已结束".to_string() }
            else { format!("连接已结束：{}", status.map(|s| s.to_string()).unwrap_or_else(|e| e.to_string())) };
        if recording && !file_ok && std::fs::metadata(&profile.record).is_ok_and(|m| m.len() == 0) { let _ = std::fs::remove_file(&profile.record); }
        if recording && success {
            let record = Recording { id: id.clone(), path: profile.record.clone(), device_name,
                started_at: core.sessions.lock().unwrap().iter().find(|s| s.id == id).map_or(finished_at, |s| s.started_at), finished_at, audio_only: !profile.video };
            match core.save(|store| {
                store.settings.recording_directory = Path::new(&profile.record).parent().unwrap().display().to_string();
                store.recordings.insert(0, record); store.recordings.truncate(30);
            }) {
                Ok(store) => { let _ = app.emit("store-changed", store); }
                Err(e) => core.log(&app, &id, &serial, "warn", format!("文件已保存，但未能更新最近录制：{e}")),
            }
        }
        {
            let mut sessions = core.sessions.lock().unwrap();
            if let Some(s) = sessions.iter_mut().find(|s| s.id == id) {
                s.status = if success { "stopped" } else { "error" }.into(); s.ended_at = Some(finished_at);
                if recording { s.recording_state = Some(if success { "saved" } else { "error" }.into()); }
                if recording || success || ["正在连接…", "正在准备录制…"].contains(&s.message.as_str()) { s.message = message.clone(); }
            }
        }
        core.stops.lock().unwrap().remove(&id);
        core.log(&app, &id, &serial, if success { "info" } else { "error" }, message.clone());
        if !success {
            use tauri_plugin_notification::NotificationExt;
            let _ = app.notification().builder().title(if recording { "录制未完成" } else { "连接已结束" }).body(&message).show();
        }
        core.push_sessions(&app);
    });
    Ok(session)
}

pub fn stop(core: &Core, id: &str, app: &AppHandle) -> Result<(), String> {
    let tx = core.stops.lock().unwrap().remove(id).ok_or("操作已结束，请稍候刷新")?;
    if let Some(s) = core.sessions.lock().unwrap().iter_mut().find(|s| s.id == id) { s.status = "stopping".into(); }
    let _ = tx.send(());
    core.push_sessions(app);
    Ok(())
}