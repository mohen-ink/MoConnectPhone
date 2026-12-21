use crate::{model::*, runtime::Runtime};
use std::{collections::{HashMap, VecDeque}, path::PathBuf, sync::{atomic::{AtomicBool, AtomicUsize, Ordering}, Arc, Mutex}};
use tauri::{AppHandle, Emitter};
use tokio::sync::oneshot;

pub struct Core {
    pub shutting_down: AtomicBool,
    pub updating: AtomicBool,
    pub pending_update: Mutex<Option<crate::updater::UpdateInfo>>,
    adb_cleaned: AtomicBool,
    pub adb_ready: tokio::sync::Mutex<Option<u16>>,
    #[cfg(target_os = "macos")]
    pub adb_server: Mutex<Option<std::process::Child>>,
    #[cfg(target_os = "macos")]
    pub adb_server_stderr: Arc<Mutex<String>>,
    pairing_busy: AtomicUsize,
    pub runtime: Runtime,
    pub data_dir: PathBuf,
    pub store: Mutex<Store>,
    pub devices: Mutex<Vec<Device>>,
    pub device_error: Mutex<Option<String>>,
    pub sessions: Mutex<Vec<Session>>,
    pub stops: Mutex<HashMap<String, oneshot::Sender<()>>>,
    pub pairing: Mutex<HashMap<String, oneshot::Sender<()>>>,
    pub pair_progress: Mutex<HashMap<String, PairProgress>>,
    pub logs: Mutex<VecDeque<LogEntry>>,
}

impl Core {
    pub fn load(runtime: Runtime, data_dir: PathBuf) -> Result<Arc<Self>, String> {
        std::fs::create_dir_all(&data_dir).map_err(|e| format!("无法创建配置目录：{e}"))?;
        let path = data_dir.join("store.json");
        let store = if path.is_file() {
            let mut json: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).map_err(|e| e.to_string())?)
                .map_err(|e| format!("配置文件损坏，请备份后修复 {}：{e}", path.display()))?;
            // 仅迁移没有模式的旧配置，保留用户显式选择的自动或直连模式。
            if let Some(settings) = json.get_mut("settings") {
                if settings.get("updateProxyMode").is_none()
                    && settings["updateProxy"].as_str().is_some_and(|s| !s.trim().is_empty()) {
                    settings["updateProxyMode"] = "custom".into();
                }
            }
            serde_json::from_value(json)
                .map_err(|e| format!("配置文件损坏，请备份后修复 {}：{e}", path.display()))?
        } else { Store::default() };
        Ok(Arc::new(Self { shutting_down: AtomicBool::new(false), adb_cleaned: AtomicBool::new(false),
            updating: AtomicBool::new(false), pending_update: Mutex::new(None),
            adb_ready: tokio::sync::Mutex::new(None), runtime, data_dir, store: Mutex::new(store),
            #[cfg(target_os = "macos")]
            adb_server: Mutex::new(None),
            #[cfg(target_os = "macos")]
            adb_server_stderr: Arc::new(Mutex::new(String::new())),
            pairing_busy: AtomicUsize::new(0),
            devices: Mutex::new(Vec::new()), device_error: Mutex::new(None), sessions: Mutex::new(Vec::new()),
            stops: Mutex::new(HashMap::new()), pairing: Mutex::new(HashMap::new()),
            pair_progress: Mutex::new(HashMap::new()), logs: Mutex::new(VecDeque::new()) }))
    }

    pub fn port(&self) -> u16 { self.store.lock().unwrap().settings.adb_port }

    pub fn begin_pairing_guard(&self) -> PairingGuard<'_> {
        self.pairing_busy.fetch_add(1, Ordering::SeqCst);
        PairingGuard { core: self }
    }

    pub fn is_pairing_busy(&self) -> bool {
        self.pairing_busy.load(Ordering::SeqCst) > 0
    }

    #[cfg(target_os = "macos")]
    pub fn adb_server_error(&self) -> String {
        self.adb_server_stderr.lock().unwrap().trim().to_string()
    }

    #[cfg(target_os = "macos")]
    pub fn stop_adb_child(&self) {
        if let Some(mut child) = self.adb_server.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn cleanup_owned_adb(&self) {
        if self.adb_cleaned.swap(true, Ordering::SeqCst) { return; }
        #[cfg(target_os = "macos")]
        self.stop_adb_child();
        self.runtime.stop_owned_adb(self.port());
    }

    pub fn save(&self, change: impl FnOnce(&mut Store)) -> Result<Store, String> {
        let mut store = self.store.lock().unwrap();
        let previous = store.clone();
        change(&mut store);
        let write = (|| {
            let bytes = serde_json::to_vec_pretty(&*store).map_err(|e| e.to_string())?;
            let tmp = self.data_dir.join("store.json.tmp");
            std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, self.data_dir.join("store.json")).map_err(|e| e.to_string())
        })();
        if let Err(e) = write { *store = previous; return Err(format!("保存配置失败：{e}")); }
        Ok(store.clone())
    }

    pub fn remember(&self, address: &str) -> Result<(), String> {
        self.save(|s| {
            if !s.history.iter().any(|d| d.address == address) {
                s.history.insert(0, HistoryDevice { address: address.into(), alias: address.into() });
                s.history.truncate(30);
            }
        })?;
        Ok(())
    }

    pub fn log(&self, app: &AppHandle, session_id: &str, serial: &str, level: &str, message: String) {
        let item = LogEntry { timestamp: now(), session_id: session_id.into(), serial: serial.into(), level: level.into(), message };
        let mut logs = self.logs.lock().unwrap();
        logs.push_back(item.clone());
        while logs.len() > 2000 { logs.pop_front(); }
        drop(logs);
        let _ = app.emit("log-entry", &item);
    }

    pub fn push_sessions(&self, app: &AppHandle) {
        let _ = app.emit("sessions-changed", self.sessions.lock().unwrap().clone());
    }

    pub fn progress(&self, app: &AppHandle, id: &str, phase: &str, message: String, address: Option<String>) {
        let p = PairProgress { id: id.into(), phase: phase.into(), message, address };
        self.pair_progress.lock().unwrap().insert(id.into(), p.clone());
        let _ = app.emit("pair-progress", p);
    }

    pub fn stop_all(&self) {
        for (_, tx) in self.stops.lock().unwrap().drain() { let _ = tx.send(()); }
        for (_, tx) in self.pairing.lock().unwrap().drain() { let _ = tx.send(()); }
    }
}

pub struct PairingGuard<'a> {
    core: &'a Core,
}

impl Drop for PairingGuard<'_> {
    fn drop(&mut self) {
        self.core.pairing_busy.fetch_sub(1, Ordering::SeqCst);
    }
}
