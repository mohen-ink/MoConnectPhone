use crate::{core::Core, model::*};
use serde::Serialize;
use std::{net::{IpAddr, SocketAddr}, sync::Arc, time::Duration};
use tauri::{AppHandle, Emitter};

pub fn endpoint(value: &str) -> Result<String, String> {
    let value = value.trim();
    let addr: SocketAddr = value.parse().map_err(|_| "请输入 IP:端口，例如 192.168.1.8:37123；IPv6 请写为 [地址]:端口".to_string())?;
    if addr.port() == 0 || addr.ip().is_unspecified() || addr.ip().is_multicast() {
        return Err("IP 或端口无效".into());
    }
    Ok(addr.to_string())
}

pub async fn run(core: &Core, args: Vec<String>, timeout: u64) -> Result<String, String> {
    core.runtime.run("adb.exe", &args, core.port(), timeout, None).await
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
        loop {
            let _ = refresh(&core, &app).await;
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    });
}

pub async fn mdns(core: &Core) -> Result<Vec<MdnsService>, String> {
    let text = run(core, vec!["mdns".into(), "services".into()], 8).await?;
    Ok(text.lines().filter_map(|line| {
        let p: Vec<_> = line.split_whitespace().collect();
        if p.len() < 3 || !p[1].starts_with("_adb-") { return None; }
        Some(MdnsService { name: p[0].into(), kind: p[1].into(), address: p[2].into() })
    }).collect())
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

pub async fn pair(core: &Core, address: &str, code: String, connection: Option<String>) -> Result<PairResult, String> {
    let address = endpoint(address)?;
    let connection = connection.filter(|s| !s.trim().is_empty()).map(|s| endpoint(&s)).transpose()?;
    if code.len() != 6 || !code.bytes().all(|c| c.is_ascii_digit()) { return Err("配对码必须为 6 位数字".into()); }
    let text = core.runtime.run("adb.exe", &["pair".into(), address.clone()], core.port(), 30, Some(format!("{code}\n"))).await?;
    if !text.to_lowercase().contains("successfully paired") { return Err(text); }
    if let Some(connection) = connection {
        return match connect(core, &connection).await {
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
                return match connect(core, target).await {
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