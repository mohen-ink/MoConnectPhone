use crate::{adb, core::Core, model::*};
use rand::{distributions::Alphanumeric, Rng};
use std::{net::SocketAddr, sync::Arc, time::Duration};
use tauri::AppHandle;
use tokio::sync::oneshot;

fn random(n: usize) -> String { rand::thread_rng().sample_iter(Alphanumeric).take(n).map(char::from).collect() }

pub async fn begin(core: Arc<Core>, app: AppHandle) -> Result<PairTicket, String> {
    #[cfg(not(target_os = "macos"))]
    adb::run(&core, vec!["mdns".into(), "check".into()], 8).await?;
    #[cfg(target_os = "macos")]
    let _ = adb::run(&core, vec!["mdns".into(), "check".into()], 8).await;
    let id = random(16);
    let name = format!("studio-{id}");
    let password = random(24);
    let ticket = PairTicket { id: id.clone(), qr: format!("WIFI:T:ADB;S:{name};P:{password};;"), expires_at: now() + 120 };
    let (tx, rx) = oneshot::channel();
    {
        let mut pairs = core.pairing.lock().unwrap();
        for (_, old) in pairs.drain() { let _ = old.send(()); }
        pairs.insert(id.clone(), tx);
    }
    core.progress(&app, &id, "waiting", "请在手机无线调试页面选择“使用二维码配对设备”并扫码".into(), None);
    tauri::async_runtime::spawn(async move {
        let work = async {
            let pairing_address = loop {
                let services = adb::mdns(&core).await?;
                if let Some(service) = services.iter().find(|s| s.kind.starts_with("_adb-tls-pairing") && s.name.trim_end_matches('.').split('.').next() == Some(name.as_str())) {
                    break service.address.clone();
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            };
            let host = pairing_address.parse::<SocketAddr>().map_err(|_| "mDNS 返回了无法识别的地址".to_string())?.ip();
            core.progress(&app, &id, "pairing", "已发现扫码设备，正在安全配对…".into(), None);
            adb::pair_with_password(&core, &pairing_address, &password, 25).await?;
            core.progress(&app, &id, "paired", "配对成功，正在发现无线连接端口…".into(), None);
            for _ in 0..12 {
                let services = adb::mdns(&core).await?;
                let found: Vec<_> = services.iter().filter(|s| s.kind.starts_with("_adb-tls-connect") && s.address.parse::<SocketAddr>().map(|a| a.ip() == host).unwrap_or(false)).collect();
                if found.len() == 1 {
                    let target = &found[0].address;
                    adb::connect_after_pairing(&core, target, Some(&found[0].name)).await?;
                    let _ = adb::refresh(&core, &app).await;
                    core.progress(&app, &id, "connected", "已配对并连接，可以开始投屏".into(), Some(target.clone()));
                    return Ok::<(), String>(());
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            core.progress(&app, &id, "manual", "配对成功，但未发现唯一连接端口。请用手机无线调试主页的 IP:端口手动连接。".into(), None);
            Ok(())
        };
        tokio::select! {
            result = tokio::time::timeout(Duration::from_secs(120), work) => {
                match result {
                    Ok(Ok(())) => {},
                    Ok(Err(e)) => core.progress(&app, &id, "error", e, None),
                    Err(_) => core.progress(&app, &id, "expired", "二维码已过期，请重新生成".into(), None),
                }
            }
            _ = rx => core.progress(&app, &id, "cancelled", "配对已取消".into(), None),
        }
        core.pairing.lock().unwrap().remove(&id);
    });
    Ok(ticket)
}
