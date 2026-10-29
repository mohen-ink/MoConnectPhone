use crate::{model::*, runtime::Runtime};
use std::{collections::{HashMap, VecDeque}, path::PathBuf, sync::{Arc, Mutex}};
use tauri::{AppHandle, Emitter};
use tokio::sync::oneshot;

pub struct Core {
    pub shutting_down: std::sync::atomic::AtomicBool,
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
            serde_json::from_slice(&std::fs::read(&path).map_err(|e| e.to_string())?)
                .map_err(|e| format!("配置文件损坏，请备份后修复 {}：{e}", path.display()))?
        } else { Store::default() };
        Ok(Arc::new(Self { shutting_down: std::sync::atomic::AtomicBool::new(false), runtime, data_dir, store: Mutex::new(store),
            devices: Mutex::new(Vec::new()), device_error: Mutex::new(None), sessions: Mutex::new(Vec::new()),
            stops: Mutex::new(HashMap::new()), pairing: Mutex::new(HashMap::new()),
            pair_progress: Mutex::new(HashMap::new()), logs: Mutex::new(VecDeque::new()) }))
    }

    pub fn port(&self) -> u16 { self.store.lock().unwrap().settings.adb_port }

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