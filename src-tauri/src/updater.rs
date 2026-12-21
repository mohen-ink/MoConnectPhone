use crate::{commands, core::Core};
use reqwest::{header::ACCEPT, redirect, Client, Proxy, StatusCode, Url};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
use tokio::{fs, io::AsyncWriteExt};

const GITHUB_REPO: &str = "mohen-ink/MoConnectPhone";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const NETWORK_ERROR: &str = "无法连接 GitHub，请检查网络或在设置中填写本地代理";
const PROXY_ERROR: &str = "代理地址无效，请使用 http、https、socks5 或 socks5h";
const MODE_ERROR: &str = "更新代理模式无效";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    body: Option<String>,
    html_url: String,
    published_at: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    current_version: &'static str,
    pub latest_version: String,
    pub has_update: bool,
    notes: String,
    release_url: String,
    published_at: String,
    asset_name: String,
    asset_url: String,
    asset_size: u64,
    sha256_url: Option<String>,
    install_mode: &'static str,
}

#[derive(Clone, Serialize)]
struct UpdateProgress {
    phase: &'static str,
    downloaded: u64,
    total: u64,
}

#[cfg(target_os = "macos")]
fn platform_proxy() -> Option<String> {
    let output = std::process::Command::new("/usr/sbin/scutil").arg("--proxy").output().ok()?;
    if !output.status.success() { return None; }
    let text = String::from_utf8_lossy(&output.stdout);
    let fields: std::collections::HashMap<_, _> = text.lines()
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.trim(), value.trim())).collect();
    ["HTTP", "HTTPS", "SOCKS"].into_iter().find_map(|kind| {
        let get = |suffix: &str| fields.get(format!("{kind}{suffix}").as_str()).copied();
        if get("Enable")? != "1" { return None; }
        let host = get("Proxy")?;
        let port = get("Port")?.parse::<u16>().ok()?;
        if host.is_empty() || port == 0 { return None; }
        let scheme = if kind == "SOCKS" { "socks5" } else { "http" };
        if host.parse::<std::net::Ipv6Addr>().is_ok() {
            Some(format!("{scheme}://[{host}]:{port}"))
        } else {
            Some(format!("{scheme}://{host}:{port}"))
        }
    })
}

#[cfg(windows)]
fn platform_proxy() -> Option<String> {
    use std::os::windows::process::CommandExt;
    let output = std::process::Command::new("reg.exe")
        .args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings"])
        .creation_flags(0x08000000).output().ok()?;
    if !output.status.success() { return None; }
    let text = String::from_utf8_lossy(&output.stdout);
    let value = |key: &str| text.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        if !fields.next()?.eq_ignore_ascii_case(key) { return None; }
        fields.nth(1)
    });
    if !matches!(value("ProxyEnable")?, "0x1" | "1") { return None; }
    let server = value("ProxyServer")?;
    // Windows 也支持按协议分别配置代理，更新请求使用 HTTPS。
    let endpoint = |kind: &str| server.split(';').find_map(|item| {
        let (name, host) = item.split_once('=')?;
        (name.eq_ignore_ascii_case(kind) && !host.is_empty()).then_some(host)
    });
    let host = if server.contains('=') { endpoint("https").or_else(|| endpoint("http"))? } else { server };
    Some(if host.contains("://") { host.to_owned() } else { format!("http://{host}") })
}

pub fn detect_system_proxy() -> Option<String> {
    #[cfg(any(target_os = "macos", windows))]
    if let Some(proxy) = platform_proxy() { return Some(proxy); }
    ["HTTPS_PROXY", "HTTP_PROXY", "ALL_PROXY"].into_iter().find_map(|key| {
        let value = std::env::var(key).ok()?;
        let proxy = value.trim();
        if proxy.is_empty() { return None; }
        // 快照只展示代理地址，避免把环境变量里的凭据传给界面。
        let (scheme, address) = proxy.split_once("://").unwrap_or(("http", proxy));
        Some(format!("{scheme}://{}", address.rsplit('@').next()?))
    })
}

pub fn validate_proxy<'a>(mode: &str, proxy: &'a str) -> Result<&'a str, String> {
    if !matches!(mode, "auto" | "off" | "custom") { return Err(MODE_ERROR.into()); }
    let proxy = proxy.trim();
    if proxy.is_empty() {
        if mode == "custom" { return Err("请输入本地代理地址".into()); }
        return Ok(proxy);
    }
    let url = Url::parse(proxy).map_err(|_| PROXY_ERROR)?;
    let authority = proxy.split_once("://").map(|(_, rest)| rest).ok_or(PROXY_ERROR)?;
    if !matches!(url.scheme(), "http" | "https" | "socks5" | "socks5h")
        || !url.has_host() || authority.starts_with(['/', '\\'])
        || proxy.contains(char::is_whitespace)
    {
        return Err(PROXY_ERROR.into());
    }
    Ok(proxy)
}

fn allowed_download(url: &Url) -> bool {
    url.scheme() == "https" && url.port().is_none()
        && url.username().is_empty() && url.password().is_none()
        && url.host_str().is_some_and(|host| {
            host == "github.com" || host == "api.github.com" || host.ends_with(".githubusercontent.com")
        })
}

fn client(mode: &str, proxy: &str) -> Result<Client, String> {
    let builder = Client::builder()
        .user_agent(format!("MoConnect/{VERSION}"))
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(60))
        .redirect(redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 10 || !allowed_download(attempt.url()) {
                attempt.error("更新重定向地址无效")
            } else {
                attempt.follow()
            }
        }));
    let builder = match mode {
        "auto" => builder,
        "off" => builder.no_proxy(),
        "custom" => builder.proxy(Proxy::all(validate_proxy(mode, proxy)?).map_err(|_| PROXY_ERROR)?),
        _ => return Err(MODE_ERROR.into()),
    };
    builder.build().map_err(|_| "无法创建更新客户端，请检查代理设置".into())
}

pub async fn test_proxy(mode: &str, proxy: &str) -> Result<u64, String> {
    let client = client(mode, proxy)?;
    let start = Instant::now();
    let response = client.get("https://api.github.com/zen").timeout(Duration::from_secs(10))
        .send().await.map_err(|e| if e.is_timeout() { "连接超时" } else { "无法连接 GitHub" })?;
    if !response.status().is_success() {
        return Err(format!("GitHub 返回 HTTP {}", response.status().as_u16()));
    }
    Ok(start.elapsed().as_millis() as u64)
}

fn version(tag: &str) -> Result<(u64, u64, u64), String> {
    let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.');
    let mut number = || parts.next().filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse::<u64>().ok()).ok_or("版本号格式无效，应为 x.y.z");
    let value = (number()?, number()?, number()?);
    if parts.next().is_some() {
        return Err("版本号格式无效，应为 x.y.z".into());
    }
    Ok(value)
}

#[cfg(target_os = "macos")]
fn package(ver: &str) -> Result<(String, &'static str), String> {
    let arch = if cfg!(target_arch = "aarch64") { "aarch64" } else { "x64" };
    Ok((format!("MoConnect_{ver}_{arch}.dmg"), "dmg"))
}

#[cfg(windows)]
fn package(ver: &str) -> Result<(String, &'static str), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("无法定位程序目录")?;
    if dir.join("Start-MoConnect.cmd").is_file()
        || (!dir.join("uninstall.exe").is_file() && dir.join("runtime").join("webview2").is_dir())
    {
        Ok((format!("MoConnect-{ver}-portable-x64.zip"), "portable"))
    } else {
        Ok((format!("MoConnect_{ver}_x64-setup.exe"), "nsis"))
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn package(_: &str) -> Result<(String, &'static str), String> {
    Err("当前平台暂不支持自动更新".into())
}

pub async fn check(mode: &str, proxy: &str) -> Result<UpdateInfo, String> {
    let response = client(mode, proxy)?
        .get(format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest"))
        .header(ACCEPT, "application/vnd.github+json")
        .send().await.map_err(|_| NETWORK_ERROR)?;
    if response.status() == StatusCode::NOT_FOUND {
        return Err("GitHub 上尚未发布正式版本".into());
    }
    if !response.status().is_success() {
        return Err(format!("检查更新失败（{}），请稍后重试", response.status()));
    }
    let release: Release = response.json().await.map_err(|_| "无法读取 GitHub 发布信息")?;
    let has_update = version(&release.tag_name)? > version(VERSION)?;
    let ver = release.tag_name.strip_prefix('v').unwrap_or(&release.tag_name);
    let (asset_name, install_mode) = package(ver)?;
    let asset = release.assets.iter().find(|a| a.name == asset_name);
    let sha256_url = release.assets.iter().find(|a| a.name == "SHA256SUMS.txt")
        .map(|a| a.browser_download_url.clone());
    Ok(UpdateInfo {
        current_version: VERSION,
        latest_version: ver.to_owned(),
        has_update,
        notes: release.body.unwrap_or_default(),
        release_url: release.html_url,
        published_at: release.published_at,
        asset_name,
        asset_url: asset.map(|a| a.browser_download_url.clone()).unwrap_or_default(),
        asset_size: asset.map_or(0, |a| a.size),
        sha256_url,
        install_mode,
    })
}

async fn fetch(client: &Client, url: &str) -> Result<reqwest::Response, String> {
    client.get(url).send().await.and_then(reqwest::Response::error_for_status)
        .map_err(|_| NETWORK_ERROR.into())
}

async fn download(client: &Client, app: &AppHandle, info: &UpdateInfo, part: &Path) -> Result<u64, String> {
    let mut response = fetch(client, &info.asset_url).await?;
    let total = response.content_length().unwrap_or(info.asset_size);
    let mut file = fs::File::create(part).await.map_err(|e| format!("无法创建安装包：{e}"))?;
    let mut hash = Sha256::new();
    let mut downloaded = 0;
    let mut last = Instant::now();
    while let Some(chunk) = response.chunk().await.map_err(|_| NETWORK_ERROR)? {
        file.write_all(&chunk).await.map_err(|e| format!("写入安装包失败：{e}"))?;
        hash.update(&chunk);
        downloaded += chunk.len() as u64;
        if last.elapsed() >= Duration::from_millis(100) {
            let _ = app.emit("update-progress", UpdateProgress { phase: "downloading", downloaded, total });
            last = Instant::now();
        }
    }
    file.flush().await.map_err(|e| format!("写入安装包失败：{e}"))?;
    drop(file);
    let _ = app.emit("update-progress", UpdateProgress { phase: "verifying", downloaded, total });
    let integrity_error = "安装包完整性校验失败，已取消更新";
    if downloaded == 0 || downloaded != info.asset_size {
        return Err(integrity_error.into());
    }
    if let Some(url) = &info.sha256_url {
        let sums = fetch(client, url).await?.text().await.map_err(|_| NETWORK_ERROR)?;
        let expected = sums.lines().find_map(|line| {
            let (sum, name) = line.trim().split_once(char::is_whitespace)?;
            (name.trim_start().trim_start_matches('*') == info.asset_name).then_some(sum)
        }).ok_or("校验清单中缺少当前安装包，已取消更新")?;
        if !expected.eq_ignore_ascii_case(&format!("{:x}", hash.finalize())) {
            return Err(integrity_error.into());
        }
    }
    Ok(downloaded)
}

pub async fn install(core: Arc<Core>, app: AppHandle, info: UpdateInfo, mode: &str, proxy: &str) -> Result<(), String> {
    if core.updating.swap(true, Ordering::SeqCst) {
        return Err("正在更新，请勿重复操作".into());
    }
    if let Err(error) = prepare(&app, &info, mode, proxy).await {
        core.updating.store(false, Ordering::SeqCst);
        return Err(error);
    }
    commands::shutdown(app);
    Ok(())
}

async fn prepare(app: &AppHandle, info: &UpdateInfo, mode: &str, proxy: &str) -> Result<(), String> {
    if info.asset_name.contains(['/', '\\']) || info.asset_name.contains("..") {
        return Err("安装包文件名无效".into());
    }
    for url in std::iter::once(&info.asset_url).chain(&info.sha256_url) {
        if !Url::parse(url).is_ok_and(|u| allowed_download(&u)) {
            return Err("更新下载地址无效".into());
        }
    }
    let target = install_target()?;
    let client = client(mode, proxy)?;
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("updates");
    fs::create_dir_all(&dir).await.map_err(|e| format!("无法创建更新缓存目录：{e}"))?;
    let path = dir.join(&info.asset_name);
    let part = dir.join(format!("{}.part", info.asset_name));
    let result = async {
        let downloaded = download(&client, app, info, &part).await?;
        fs::rename(&part, &path).await.map_err(|e| format!("保存安装包失败：{e}"))?;
        let _ = app.emit("update-progress", UpdateProgress { phase: "installing", downloaded, total: downloaded });
        launch(&path, &target, info.install_mode).map_err(|e| format!("无法启动更新程序：{e}"))
    }.await;
    if result.is_err() {
        let _ = fs::remove_file(part).await;
    }
    result
}

fn install_target() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("无法定位当前程序：{e}"))?;
    #[cfg(target_os = "macos")]
    {
        exe.ancestors().find(|p| p.extension().is_some_and(|ext| ext == "app") && p.is_dir())
            .map(Path::to_owned)
            .ok_or_else(|| "开发模式不支持原地自动更新，请安装正式版 .dmg 后使用".into())
    }
    #[cfg(not(target_os = "macos"))]
    Ok(exe)
}

#[cfg(target_os = "macos")]
const SCRIPT: &str = r#"#!/bin/sh
set -eu
PARENT=$1
DMG=$2
TARGET_APP=$3
MOUNT=""
attached=0
reopen=0
cleanup() {
    if [ "$attached" = 1 ]; then hdiutil detach "$MOUNT" -force || true; fi
    if [ -n "$MOUNT" ]; then rmdir "$MOUNT" 2>/dev/null || true; fi
    rm -f "$DMG" "$0"
    if [ "$reopen" = 1 ] && [ -d "$TARGET_APP" ]; then open -n "$TARGET_APP"; fi
}
trap cleanup EXIT
n=0
while kill -0 "$PARENT" 2>/dev/null; do
    [ "$n" -lt 30 ] || exit 1
    sleep 1
    n=$((n+1))
done
reopen=1
MOUNT=$(mktemp -d "${TMPDIR%/}/moconnect-mount.XXXXXX")
hdiutil attach "$DMG" -nobrowse -readonly -mountpoint "$MOUNT"
attached=1
for SRC_APP in "$MOUNT"/*.app; do
    [ -d "$SRC_APP" ] && break
done
[ -d "$SRC_APP" ] && [ ! -L "$SRC_APP" ] || exit 1
BACKUP="$TARGET_APP.backup-$PARENT"
REPLACE=$(cat <<'SH'
set -eu
SRC_APP=$1
TARGET_APP=$2
BACKUP=$3
[ ! -e "$BACKUP" ] && [ ! -L "$BACKUP" ] || exit 1
mv "$TARGET_APP" "$BACKUP"
if ! ditto "$SRC_APP" "$TARGET_APP"; then
    rm -rf "$TARGET_APP"
    mv "$BACKUP" "$TARGET_APP"
    exit 1
fi
rm -rf "$BACKUP"
xattr -dr com.apple.quarantine "$TARGET_APP" 2>/dev/null || true
SH
)
if [ -w "$(dirname "$TARGET_APP")" ]; then
    /bin/sh -c "$REPLACE" sh "$SRC_APP" "$TARGET_APP" "$BACKUP"
else
    osascript - "$REPLACE" "$SRC_APP" "$TARGET_APP" "$BACKUP" <<'APPLE'
on run argv
    set cmd to "/bin/sh -c " & quoted form of (item 1 of argv) & " sh"
    repeat with i from 2 to 4
        set cmd to cmd & " " & quoted form of (item i of argv)
    end repeat
    do shell script cmd with administrator privileges
end run
APPLE
fi
"#;

#[cfg(windows)]
const SCRIPT: &str = r#"param([int]$parentId, [string]$installer, [string]$exePath, [string]$mode)
$ErrorActionPreference = 'Stop'
$tempDir = $null
try {
    $parent = Get-Process -Id $parentId -ErrorAction SilentlyContinue
    if ($parent -and !$parent.WaitForExit(30000)) { exit 1 }
    Start-Sleep -Milliseconds 500
    if ($mode -eq 'nsis') {
        Start-Process -FilePath $installer -ArgumentList '/S' -Wait
    } else {
        $tempDir = Join-Path $env:TEMP ([guid]::NewGuid().ToString())
        Expand-Archive -LiteralPath $installer -DestinationPath $tempDir
        $items = @(Get-ChildItem -LiteralPath $tempDir -Force)
        if ($items.Count -eq 1 -and $items[0].PSIsContainer -and $items[0].Name -eq 'MoConnect-portable') {
            $items = Get-ChildItem -LiteralPath $items[0].FullName -Force
        }
        $dest = [IO.Path]::GetDirectoryName($exePath)
        foreach ($item in $items) {
            Copy-Item -LiteralPath $item.FullName -Destination $dest -Recurse -Force
        }
    }
    Start-Process -FilePath $exePath
} finally {
    if ($tempDir) { Remove-Item -LiteralPath $tempDir -Recurse -Force -ErrorAction SilentlyContinue }
    Remove-Item -LiteralPath $installer, $PSCommandPath -Force -ErrorAction SilentlyContinue
}
"#;

#[cfg(any(target_os = "macos", windows))]
fn launch(installer: &Path, target: &Path, mode: &str) -> std::io::Result<()> {
    use std::{fs::OpenOptions, io::Write, process::{Command, Stdio}};

    let pid = std::process::id();
    let ext = if cfg!(windows) { "ps1" } else { "sh" };
    let script = std::env::temp_dir().join(format!("moconnect-update-{pid}.{ext}"));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(target_os = "macos")]
    let mut command = {
        use std::os::unix::{fs::OpenOptionsExt, process::CommandExt};
        options.mode(0o700);
        let mut cmd = Command::new("/bin/sh");
        cmd.process_group(0).env("TMPDIR", std::env::temp_dir());
        cmd
    };
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
            .creation_flags(0x08000000 | 0x00000008);
        cmd
    };

    let mut file = options.open(&script)?;
    let result = (|| {
        #[cfg(windows)]
        file.write_all(b"\xef\xbb\xbf")?;
        file.write_all(SCRIPT.as_bytes())?;
        drop(file);
        command.arg(&script).arg(pid.to_string()).arg(installer).arg(target).arg(mode)
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(script);
    }
    result
}

#[cfg(not(any(target_os = "macos", windows)))]
fn launch(_: &Path, _: &Path, _: &str) -> std::io::Result<()> {
    Err(std::io::Error::other("当前平台暂不支持自动更新"))
}
