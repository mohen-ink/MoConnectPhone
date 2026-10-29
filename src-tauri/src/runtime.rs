use serde::Serialize;
use std::{path::PathBuf, process::Stdio, time::Duration};
use tauri::{AppHandle, Manager};
use tokio::{io::AsyncWriteExt, process::Command};

#[derive(Clone)]
pub struct Runtime {
    pub dir: PathBuf,
    pub missing: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeInfo {
    pub directory: String,
    pub missing: Vec<String>,
    pub adb_version: String,
    pub scrcpy_version: String,
    pub data_directory: String,
}

impl Runtime {
    pub fn locate(app: &AppHandle) -> Self {
        let mut paths = Vec::new();
        if cfg!(debug_assertions) {
            paths.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../vendor/scrcpy"));
        }
        if let Ok(p) = app.path().resource_dir() { paths.push(p.join("runtime/scrcpy")); }
        if let Ok(p) = std::env::current_exe() {
            if let Some(p) = p.parent() { paths.push(p.join("runtime/scrcpy")); }
        }
        let dir = paths.iter().find(|p| p.join("scrcpy.exe").is_file()).cloned()
            .unwrap_or_else(|| paths.first().cloned().unwrap_or_default());
        let required = ["scrcpy.exe", "scrcpy-server", "adb.exe", "AdbWinApi.dll", "AdbWinUsbApi.dll",
            "SDL3.dll", "avcodec-63.dll", "avformat-63.dll", "avutil-61.dll", "swresample-7.dll", "libusb-1.0.dll"];
        let missing = required.into_iter().filter(|f| !dir.join(f).is_file()).map(str::to_owned).collect();
        Self { dir, missing }
    }

    pub fn command(&self, program: &str, port: u16) -> Result<Command, String> {
        if !self.missing.is_empty() { return Err(format!("内置运行时不完整：{}", self.missing.join("、"))); }
        let mut cmd = Command::new(self.dir.join(program));
        cmd.current_dir(&self.dir)
            .env("ADB", self.dir.join("adb.exe"))
            .env("SCRCPY_SERVER_PATH", self.dir.join("scrcpy-server"))
            .env("ADB_SERVER_SOCKET", format!("tcp:127.0.0.1:{port}"))
            .env("ANDROID_ADB_SERVER_PORT", port.to_string())
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        Ok(cmd)
    }

    pub async fn run(&self, program: &str, args: &[String], port: u16, seconds: u64, input: Option<String>) -> Result<String, String> {
        let mut cmd = self.command(program, port)?;
        cmd.args(args);
        if input.is_some() { cmd.stdin(Stdio::piped()); }
        let mut child = cmd.spawn().map_err(|e| format!("无法启动 {program}：{e}"))?;
        if let Some(input) = input {
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(input.as_bytes()).await.map_err(|e| e.to_string())?;
                stdin.shutdown().await.map_err(|e| e.to_string())?;
            }
        }
        let output = tokio::time::timeout(Duration::from_secs(seconds), child.wait_with_output())
            .await.map_err(|_| format!("{program} 操作超时，请检查手机授权和网络"))?
            .map_err(|e| e.to_string())?;
        let text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        if !output.status.success() { return Err(text.trim().to_string()); }
        Ok(text.trim().to_string())
    }
}