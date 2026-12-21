import { readFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const version = process.argv[2]?.trim().replace(/^v/, "");
if (!version) {
  console.error("用法：node scripts/release-notes.mjs <版本号或 v 标签>");
  process.exit(1);
}

const text = await readFile(path.join(root, "CHANGELOG.md"), "utf8");
const escaped = version.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const start = new RegExp(`^##\\s*\\[v?${escaped}\\]`);
const anySection = /^##\s*\[/;
const lines = text.split(/\r?\n/);

const begin = lines.findIndex(line => start.test(line));
if (begin === -1) {
  console.error(`CHANGELOG.md 中没有 ${version} 的版本小节，请先补充 ## [${version}] - YYYY-MM-DD 再发布。`);
  process.exit(1);
}

const end = lines.findIndex((line, i) => i > begin && anySection.test(line));
const body = lines.slice(begin + 1, end === -1 ? lines.length : end).join("\n").trim();
if (!body) {
  console.error(`CHANGELOG.md 中 ${version} 的版本小节没有内容。`);
  process.exit(1);
}

process.stdout.write(`${body}\n`);
