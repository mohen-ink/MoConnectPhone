import { access, cp, mkdir, readdir, writeFile } from "node:fs/promises";
import { spawn } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const installer = process.env.WEBVIEW2_OFFLINE_INSTALLER
  || path.join(root, "vendor", "webview2", "MicrosoftEdgeWebView2RuntimeInstallerX64.exe");
try { await access(installer); }
catch { throw new Error("需要随包 WebView2 离线安装器：请将微软 x64 官方离线安装器放到 vendor/webview2/MicrosoftEdgeWebView2RuntimeInstallerX64.exe，或设置 WEBVIEW2_OFFLINE_INSTALLER。不会静默回退为依赖系统环境的包。"); }

await new Promise((resolve, reject) => {
  const child = spawn(process.platform === "win32" ? "npm.cmd" : "npm", ["run", "tauri", "build", "--", "--no-bundle"], {
    cwd: root, stdio: "inherit", shell: process.platform === "win32",
  });
  child.on("error", reject);
  child.on("exit", code => code === 0 ? resolve() : reject(new Error(`构建失败：${code}`)));
});

const output = path.join(root, "release", "MoConnect-portable");
try {
  const contents = await readdir(output);
  if (contents.length) throw new Error(`输出目录非空，请先手动移走旧目录，避免覆盖配置或录制文件：${output}`);
} catch (e) { if (e.code !== "ENOENT") throw e; }
await mkdir(path.join(output, "runtime", "webview2"), { recursive: true });
await cp(path.join(root, "src-tauri", "target", "release", "mo-connect.exe"), path.join(output, "MoConnect.exe"));
await cp(path.join(root, "vendor", "scrcpy"), path.join(output, "runtime", "scrcpy"), { recursive: true });
await cp(installer, path.join(output, "runtime", "webview2", "setup.exe"));
await writeFile(path.join(output, "Start-MoConnect.cmd"), [
  "@echo off",
  "setlocal",
  'start /wait "" "%~dp0runtime\\webview2\\setup.exe" /silent /install',
  'start "" "%~dp0MoConnect.exe"',
  "endlocal",
  "",
].join("\r\n"));
console.log(`绿色目录已生成：${output}。首次运行请用 Start-MoConnect.cmd 安装随附 WebView2。配置仍保存在 Windows 用户配置目录。`);