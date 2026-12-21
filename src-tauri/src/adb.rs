use crate::{core::Core, model::*, runtime::ADB_BIN};
use serde::Serialize;
use std::{net::{IpAddr, SocketAddr}, sync::{atomic::Ordering, Arc}, time::Duration};
use tauri::{AppHandle, Emitter};

pub fn endpoint(value: &str) -> Result<String, String> {
    let value = value.trim();
    let addr: SocketAddr = value.parse().map_err(|_| "请输入 IP:端口，例如 192.168.1.8:37123；IPv6 请写为 [地址]:端口".to_string())?;
    if addr.port() == 0 || addr.ip().is_unspecified() || addr.ip().is_multicast() {
        return Err("IP 或端口无效".into());
    }
    Ok(addr.to_string())
}

#[cfg(target_os = "macos")]
fn owned_server_alive(core: &Core) -> bool {
    let mut server = core.adb_server.lock().unwrap();
    match server.as_mut() {
        Some(child) => match child.try_wait() {
            Ok(None) => true,
            _ => {
                *server = None;
                false
            }
        },
        None => false,
    }
}

#[cfg(target_os = "macos")]
async fn ensure_server(core: &Core) -> Result<u16, String> {
    use std::net::TcpStream;
    use tokio::time::{sleep_until, Instant};

    let mut ready = core.adb_ready.lock().await;
    if core.shutting_down.load(Ordering::SeqCst) { return Err("软件正在退出，请稍候".into()); }
    let port = core.port();
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let probe = Duration::from_millis(300);
    if TcpStream::connect_timeout(&addr, probe).is_ok() {
        if *ready != Some(port) { core.stop_adb_child(); }
        *ready = Some(port);
        return Ok(port);
    }

    // 自有 server 子进程仍在同端口存活时，先重试探测，避免单次短暂抖动误杀正在处理的配对或连接。
    if *ready == Some(port) && owned_server_alive(core) {
        for _ in 0..3 {
            tokio::time::sleep(Duration::from_millis(150)).await;
            if core.shutting_down.load(Ordering::SeqCst) { return Err("软件正在退出，请稍候".into()); }
            if TcpStream::connect_timeout(&addr, Duration::from_millis(400)).is_ok() {
                return Ok(port);
            }
            if !owned_server_alive(core) { break; }
        }
        if core.is_pairing_busy() && owned_server_alive(core) {
            return Ok(port);
        }
    }

    core.stop_adb_child();
    {
        let mut server = core.adb_server.lock().unwrap();
        if core.shutting_down.load(Ordering::SeqCst) { return Err("软件正在退出，请稍候".into()); }
        *server = Some(core.runtime.spawn_adb_server(port, Arc::clone(&core.adb_server_stderr))?);
        *ready = Some(port);
    }
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let exited = {
            let mut server = core.adb_server.lock().unwrap();
            let child = server.as_mut().ok_or("ADB 服务已停止")?;
            match child.try_wait().map_err(|e| format!("无法检查 ADB 服务：{e}"))? {
                Some(status) => {
                    *server = None;
                    Some(status)
                }
                None => None,
            }
        };
        if let Some(status) = exited {
            tokio::time::sleep(Duration::from_millis(30)).await;
            let detail = core.adb_server_error();
            return if detail.is_empty() {
                Err(format!("ADB 服务提前退出（{status}）"))
            } else {
                Err(format!("ADB 服务提前退出（{status}）：{detail}"))
            };
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            core.stop_adb_child();
            let detail = core.adb_server_error();
            return if detail.is_empty() {
                Err(format!("ADB 服务启动超时，端口 {port} 未就绪"))
            } else {
                Err(format!("ADB 服务启动超时，端口 {port} 未就绪：{detail}"))
            };
        }
        if TcpStream::connect_timeout(&addr, probe.min(remaining)).is_ok() { return Ok(port); }
        sleep_until(deadline.min(Instant::now() + Duration::from_millis(50))).await;
    }
}

#[cfg(not(target_os = "macos"))]
async fn ensure_server(core: &Core) -> Result<u16, String> {
    if core.shutting_down.load(Ordering::SeqCst) { return Err("软件正在退出，请稍候".into()); }
    let mut ready = core.adb_ready.lock().await;
    if core.shutting_down.load(Ordering::SeqCst) { return Err("软件正在退出，请稍候".into()); }
    let port = core.port();
    if *ready != Some(port) {
        core.runtime.run(ADB_BIN, &["start-server".into()], port, 8, None).await?;
        *ready = Some(port);
        if core.shutting_down.load(Ordering::SeqCst) { return Err("软件正在退出，请稍候".into()); }
    }
    Ok(port)
}

pub async fn run(core: &Core, args: Vec<String>, timeout: u64) -> Result<String, String> {
    let port = ensure_server(core).await?;
    core.runtime.run(ADB_BIN, &args, port, timeout, None).await
}

pub fn devices(text: &str) -> Vec<Device> {
    text.lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        let serial = words.next()?;
        let status = words.next()?;
        if !["device", "unauthorized", "offline", "recovery", "sideload", "bootloader", "rescue"].contains(&status) { return None; }
        let details: Vec<_> = words.collect();
        let field = |prefix: &str| details.iter().find_map(|x| x.strip_prefix(prefix)).unwrap_or("").replace('_', " ");
        let connection = if serial.contains("._adb-tls-") || serial.parse::<SocketAddr>().is_ok() { "Wi-Fi" } else { "USB" };
        let model = field("model:");
        Some(Device { serial: serial.into(), status: status.into(), model: if model.is_empty() { serial.into() } else { model },
            product: field("product:"), connection: connection.into() })
    }).collect()
}

pub async fn refresh(core: &Core, app: &AppHandle) -> Result<Vec<Device>, String> {
    match run(core, vec!["devices".into(), "-l".into()], 8).await {
        Ok(text) => {
            let list = devices(&text);
            *core.devices.lock().unwrap() = list.clone();
            *core.device_error.lock().unwrap() = None;
            let _ = app.emit("devices-changed", &list);
            let _ = app.emit("device-error", Option::<String>::None);
            Ok(list)
        }
        Err(e) => {
            *core.device_error.lock().unwrap() = Some(e.clone());
            let _ = app.emit("device-error", Some(e.clone()));
            Err(e)
        }
    }
}

pub fn watch(core: Arc<Core>, app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        while !core.shutting_down.load(Ordering::SeqCst) {
            if !core.is_pairing_busy() {
                let _ = refresh(&core, &app).await;
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    });
}

pub async fn mdns(core: &Core) -> Result<Vec<MdnsService>, String> {
    let list: Vec<MdnsService> = match run(core, vec!["mdns".into(), "services".into()], 8).await {
        Ok(text) => text.lines().filter_map(|line| {
            let p: Vec<_> = line.split_whitespace().collect();
            if p.len() < 3 || !p[1].starts_with("_adb-") { return None; }
            Some(MdnsService { name: p[0].into(), kind: p[1].trim_end_matches('.').into(), address: p[2].into() })
        }).collect(),
        Err(e) => {
            #[cfg(target_os = "macos")]
            { let _ = e; Vec::new() }
            #[cfg(not(target_os = "macos"))]
            { return Err(e); }
        }
    };
    #[cfg(target_os = "macos")]
    let list = {
        let mut list = list;
        if let Ok(bonjour) = tokio::task::spawn_blocking(crate::mdns_macos::discover_all).await {
            for item in bonjour {
                if !list.iter().any(|s| s.name == item.name && s.kind == item.kind && s.address == item.address) {
                    list.push(item);
                }
            }
        }
        list
    };
    Ok(list)
}

pub async fn connect(core: &Core, address: &str) -> Result<String, String> {
    let address = endpoint(address)?;
    let text = run(core, vec!["connect".into(), address.clone()], 20).await?;
    let lower = text.to_lowercase();
    if !(lower.contains("connected to") || lower.contains("already connected")) { return Err(text); }
    core.remember(&address)?;
    Ok(text)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairResult { pub paired: bool, pub connected: bool, pub message: String, pub address: Option<String> }

fn format_pair_error(text: &str) -> String {
    if let Some(reason) = text.lines().find(|line| line.to_ascii_lowercase().contains("protocol fault")) {
        let reason: String = reason.trim().chars().take(180).collect();
        return format!("配对通信意外中断（ADB 服务连接关闭或配对会话异常），请重新生成二维码或重新进入手机配对页面后重试。原始原因：{reason}");
    }
    let reason = text.lines().find(|line| {
        let line = line.to_ascii_lowercase();
        ["no route to host", "unable to start pairing client", "failed to connect"]
            .iter().any(|s| line.contains(s))
    });
    if let Some(reason) = reason {
        let reason: String = reason.trim().chars().take(180).collect();
        let mac = if cfg!(target_os = "macos") {
            "请在「系统设置 → 隐私与安全性 → 本地网络」中允许 MoConnect。若已开启，请关闭后重新打开，并重启 MoConnect。"
        } else { "" };
        return format!("无法访问手机的配对端口，连接可能被拦截。{mac}请确认手机与电脑在同一局域网，且代理未拦截局域网流量。原始原因：{reason}");
    }
    if text.is_empty() { "配对失败，请重新配对".into() } else { text.to_string() }
}

pub async fn pair_with_password(core: &Core, address: &str, password: &str, timeout: u64) -> Result<(), String> {
    let _pairing = core.begin_pairing_guard();
    let port = ensure_server(core).await?;
    let result = core.runtime.run(ADB_BIN, &["pair".into(), address.into()], port, timeout, Some(format!("{password}\n"))).await;
    let text = match result {
        Ok(text) if text.to_ascii_lowercase().contains("successfully paired") => return Ok(()),
        Ok(text) | Err(text) => text,
    };
    Err(format_pair_error(&text))
}

pub async fn connect_after_pairing(core: &Core, address: &str, service_name: Option<&str>) -> Result<String, String> {
    let _pairing = core.begin_pairing_guard();
    let address = endpoint(address)?;
    // ADB 可能正通过 mDNS 自动连接，预留更充分的握手窗口，避免立即补连产生竞态。
    for attempt in 0..5 {
        if attempt > 0 { tokio::time::sleep(Duration::from_secs(1)).await; }
        let Ok(text) = run(core, vec!["devices".into(), "-l".into()], 8).await else { continue };
        let online: Vec<_> = devices(&text).into_iter().filter(|d| d.status == "device").collect();
        let has_service = |name: &str| {
            let serial = format!("{}._adb-tls-connect._tcp", name.trim_end_matches('.'));
            online.iter().any(|d| d.serial.trim_end_matches('.') == serial)
        };
        let connected = online.iter().any(|d| d.serial == address) || match service_name {
            Some(name) => has_service(name),
            // 手填端口时只认完整地址对应的服务，不能仅凭主机 IP 判断。
            None if attempt >= 1 && online.iter().any(|d| d.serial.contains("._adb-tls-connect.")) =>
                mdns(core).await.unwrap_or_default().iter().any(|s|
                    s.kind.starts_with("_adb-tls-connect") && s.address == address && has_service(&s.name)),
            None => false,
        };
        if connected {
            core.remember(&address)?;
            return Ok("已配对并连接".into());
        }
    }
    connect(core, &address).await
}

pub async fn pair(core: &Core, address: &str, code: String, connection: Option<String>) -> Result<PairResult, String> {
    let address = endpoint(address)?;
    let connection = connection.filter(|s| !s.trim().is_empty()).map(|s| endpoint(&s)).transpose()?;
    if code.len() != 6 || !code.bytes().all(|c| c.is_ascii_digit()) { return Err("配对码必须为 6 位数字".into()); }
    pair_with_password(core, &address, &code, 30).await?;
    if let Some(connection) = connection {
        return match connect_after_pairing(core, &connection, None).await {
            Ok(msg) => Ok(PairResult { paired: true, connected: true, message: msg, address: Some(connection) }),
            Err(e) => Ok(PairResult { paired: true, connected: false, message: format!("配对成功，但连接失败：{e}。请填写无线调试主页的连接端口重试。"), address: Some(connection) }),
        };
    }
    let host = address.parse::<SocketAddr>().unwrap().ip();
    for _ in 0..4 {
        if let Ok(list) = mdns(core).await {
            let matches: Vec<_> = list.into_iter().filter(|s| s.kind.starts_with("_adb-tls-connect") && s.address.parse::<SocketAddr>().map(|a| a.ip() == host).unwrap_or(false)).collect();
            if matches.len() == 1 {
                let target = &matches[0].address;
                return match connect_after_pairing(core, target, Some(&matches[0].name)).await {
                    Ok(msg) => Ok(PairResult { paired: true, connected: true, message: msg, address: Some(target.clone()) }),
                    Err(e) => Ok(PairResult { paired: true, connected: false, message: format!("配对成功，连接失败：{e}"), address: Some(target.clone()) }),
                };
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    Ok(PairResult { paired: true, connected: false,
        message: "配对成功；未发现连接端口，请回到手机“无线调试”主页填写 IP 与端口手动连接。配对端口不能用作连接端口。".into(), address: None })
}

pub async fn usb_to_wifi(core: &Core, serial: &str) -> Result<String, String> {
    let is_usb = core.devices.lock().unwrap().iter().any(|d| d.serial == serial && d.connection == "USB" && d.status == "device");
    if !is_usb { return Err("请先选择一台已授权的 USB 设备".into()); }
    let text = run(core, vec!["-s".into(), serial.into(), "shell".into(), "ip".into(), "-f".into(), "inet".into(), "addr".into(), "show".into(), "wlan0".into()], 10).await?;
    let words: Vec<_> = text.split_whitespace().collect();
    let ip = words.windows(2).find_map(|p| if p[0] == "inet" { p[1].split('/').next()?.parse::<IpAddr>().ok() } else { None })
        .ok_or("未获取 Wi-Fi 地址，请确认手机已连接与电脑相通的 Wi-Fi")?;
    run(core, vec!["-s".into(), serial.into(), "tcpip".into(), "5555".into()], 15).await?;
    tokio::time::sleep(Duration::from_secs(2)).await;
    connect(core, &SocketAddr::new(ip, 5555).to_string()).await
}
