import { spawn } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const extra = process.argv.slice(2);
const tauriArgs = ["run", "tauri", "--", "build"];

if (process.platform === "darwin") {
  let target = "";
  for (let i = 0; i < extra.length; i++) {
    if (extra[i] === "--target" && extra[i + 1]) {
      target = extra[i + 1];
      break;
    }
    if (extra[i].startsWith("--target=")) {
      target = extra[i].slice("--target=".length);
      break;
    }
  }
  const arch = target.startsWith("x86_64-")
    ? "x86_64"
    : target.startsWith("aarch64-")
      ? "aarch64"
      : process.arch === "arm64"
        ? "aarch64"
        : "x86_64";
  tauriArgs.push("--config", path.join("src-tauri", `tauri.macos-${arch}.conf.json`));
}

tauriArgs.push(...extra);

await new Promise((resolve, reject) => {
  const child = spawn(process.platform === "win32" ? "npm.cmd" : "npm", tauriArgs, {
    cwd: root,
    stdio: "inherit",
    shell: process.platform === "win32",
  });
  child.on("error", reject);
  child.on("exit", code => code === 0 ? resolve() : reject(new Error(`构建失败：${code}`)));
});
