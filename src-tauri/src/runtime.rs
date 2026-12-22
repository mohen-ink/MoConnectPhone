use serde::Serialize;
use std::{path::PathBuf, process::Stdio, time::Duration};
use tauri::{AppHandle, Manager};
use tokio::{io::AsyncWriteExt, process::Command};

pub const SCRCPY_BIN: &str = if cfg!(windows) { "scrcpy.exe" } else { "scrcpy" };
pub const ADB_BIN: &str = if cfg!(windows) { "adb.exe" } else { "adb" };

#[cfg(target_os = "macos")]
fn owned_adb_running(adb: &std::path::Path) -> bool {
    use std::{ffi::{c_void, OsStr}, os::unix::ffi::OsStrExt, path::Path};
    #[link(name = "proc")]
    extern "C" {
        fn proc_listallpids(buffer: *mut c_void, size: i32) -> i32;
        fn proc_pidpath(pid: i32, buffer: *mut c_void, size: u32) -> i32;
    }

    let Ok(expected) = adb.canonicalize() else { return false };
    let count = unsafe { proc_listallpids(std::ptr::null_mut(), 0) };
    if count <= 0 { return false; }
    let mut pids = vec![0i32; count as usize + 32];
    let n = unsafe { proc_listallpids(pids.as_mut_ptr().cast(), std::mem::size_of_val(&pids[..]) as i32) };
    let mut buffer = [0u8; 4096];
    pids.into_iter().take(n.max(0) as usize).any(|pid| {
        let len = unsafe { proc_pidpath(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
        if len <= 0 { return false; }
        let path = Path::new(OsStr::from_bytes(&buffer[..len as usize]));
        path.ends_with(ADB_BIN) && path.canonicalize().is_ok_and(|p| p == expected)
    })
}

#[cfg(windows)]
fn owned_adb_running(adb: &std::path::Path) -> bool {
    use std::{ffi::{c_void, OsString}, os::windows::ffi::OsStringExt, path::Path};
    type Handle = *mut c_void;
    const TH32CS_SNAPPROCESS: u32 = 0x00000002;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    #[repr(C)]
    struct ProcessEntry32W {
        size: u32, usage: u32, pid: u32, heap_id: usize, module_id: u32, threads: u32,
        parent_pid: u32, priority: i32, flags: u32, exe: [u16; 260],
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
        fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn QueryFullProcessImageNameW(process: Handle, flags: u32, path: *mut u16, len: *mut u32) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }
    fn normalized(path: &Path) -> Option<String> {
        Some(path.canonicalize().ok()?.to_str()?.trim_start_matches(r"\\?\").to_lowercase())
    }

    fn process_path(pid: u32) -> Option<String> {
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if process.is_null() { return None; }
        let mut path = vec![0u16; 32768];
        let mut len = path.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) };
        unsafe { CloseHandle(process); }
        if ok == 0 { return None; }
        normalized(Path::new(&OsString::from_wide(&path[..len as usize])))
    }

    let Some(expected) = normalized(adb) else { return false };
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == -1isize as Handle { return false; }
        let mut entry: ProcessEntry32W = std::mem::zeroed();
        entry.size = std::mem::size_of::<ProcessEntry32W>() as u32;
        let mut found = false;
        let mut ok = Process32FirstW(snapshot, &mut entry);
        while ok != 0 {
            let name = entry.exe.split(|&c| c == 0).next().unwrap_or_default();
            if String::from_utf16_lossy(name).eq_ignore_ascii_case(ADB_BIN)
                && process_path(entry.pid).as_ref() == Some(&expected) {
                found = true;
                break;
            }
            ok = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        found
    }
}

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
            let vendor = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
                "../vendor/scrcpy-macos-aarch64"
            } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
                "../vendor/scrcpy-macos-x86_64"
            } else {
                "../vendor/scrcpy"
            };
            paths.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(vendor));
        }
        if let Ok(p) = app.path().resource_dir() { paths.push(p.join("runtime/scrcpy")); }
        if let Ok(p) = std::env::current_exe() {
            if let Some(p) = p.parent() { paths.push(p.join("runtime/scrcpy")); }
        }
        let dir = paths.iter().find(|p| p.join(SCRCPY_BIN).is_file()).cloned()
            .unwrap_or_else(|| paths.first().cloned().unwrap_or_default());
        #[cfg(windows)]
        let required: &[&str] = &["scrcpy.exe", "scrcpy-server", "adb.exe", "AdbWinApi.dll", "AdbWinUsbApi.dll",
            "SDL3.dll", "avcodec-63.dll", "avformat-63.dll", "avutil-61.dll", "swresample-7.dll", "libusb-1.0.dll"];
        #[cfg(not(windows))]
        let required: &[&str] = &["scrcpy", "scrcpy-server", "adb"];
        let missing = required.iter().copied().filter(|f| !dir.join(f).is_file()).map(str::to_owned).collect();
        Self { dir, missing }
    }

    #[cfg(target_os = "macos")]
    pub fn spawn_adb_server(&self, port: u16, stderr_buf: std::sync::Arc<std::sync::Mutex<String>>) -> Result<std::process::Child, String> {
        use std::io::Read;
        // 保持为应用的直接子进程，避免 fork-server 脱离本地网络权限归属。
        let port = port.to_string();
        stderr_buf.lock().unwrap().clear();
        let mut child = std::process::Command::new(self.dir.join(ADB_BIN))
            .args(["-P", &port, "nodaemon", "server"])
            .current_dir(&self.dir)
            .env("ANDROID_ADB_SERVER_PORT", &port)
            // 避免 macOS 上 ADB 37.0.1 处理 mDNS 错误时采集回溯触发 libunwind 崩溃。
            .env("RUST_LIB_BACKTRACE", "0")
            .env_remove("ADB_SERVER_SOCKET")
            .env_remove("ANDROID_ADB_SERVER_ADDRESS")
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped())
            .spawn().map_err(|e| format!("无法启动 ADB 服务：{e}"))?;
        if let Some(mut stderr) = child.stderr.take() {
            std::thread::spawn(move || {
                let mut buf = [0u8; 256];
                while let Ok(n) = stderr.read(&mut buf) {
                    if n == 0 { break; }
                    let mut out = stderr_buf.lock().unwrap();
                    if out.len() < 1024 {
                        let text = String::from_utf8_lossy(&buf[..n]);
                        let remain = 1024 - out.len();
                        out.extend(text.chars().take(remain));
                    }
                }
            });
        }
        Ok(child)
    }

    #[cfg(any(windows, target_os = "macos"))]
    pub fn stop_owned_adb(&self, port: u16) {
        #[cfg(windows)]
        use std::os::windows::process::CommandExt;
        let adb = self.dir.join(ADB_BIN);
        if !owned_adb_running(&adb) { return; }
        let mut cmd = std::process::Command::new(adb);
        cmd.arg("kill-server").current_dir(&self.dir)
            .env("ANDROID_ADB_SERVER_PORT", port.to_string())
            .env_remove("ADB_SERVER_SOCKET")
            .env_remove("ANDROID_ADB_SERVER_ADDRESS")
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(target_os = "macos")]
        cmd.env("RUST_LIB_BACKTRACE", "0");
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        let Ok(mut child) = cmd.spawn() else { return };
        let deadline = std::time::Instant::now() + Duration::from_millis(1500);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) if std::time::Instant::now() < deadline => std::thread::sleep(Duration::from_millis(25)),
                _ => break,
            }
        }
        if child.kill().is_ok() { let _ = child.wait(); }
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn stop_owned_adb(&self, _port: u16) {}

    pub fn command(&self, program: &str, port: u16) -> Result<Command, String> {
        if !self.missing.is_empty() { return Err(format!("内置运行时不完整：{}", self.missing.join("、"))); }
        let mut cmd = Command::new(self.dir.join(program));
        cmd.current_dir(&self.dir)
            .env("ADB", self.dir.join(ADB_BIN))
            .env("SCRCPY_SERVER_PATH", self.dir.join("scrcpy-server"))
            .env_remove("ADB_SERVER_SOCKET")
            .env_remove("ANDROID_ADB_SERVER_ADDRESS")
            .env("ANDROID_ADB_SERVER_PORT", port.to_string())
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        #[cfg(target_os = "macos")]
        cmd.env("RUST_LIB_BACKTRACE", "0");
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
