import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

export const SCAN_ROOT = "src/desktop/tauri/src";
export const KERNEL_ROOT = "src/desktop/tauri/crates/fuyu-kernel/src";
export const KERNEL_PREFIX = "fuyu-kernel/";
export const ENTRY_FILE = "island/entry.rs";
const ALLOWLIST = "island-event-allowlist.json";
const LABEL = "WINDOW_LABEL";

function islandNames(path, source) {
  const names = new Set();
  if (path === "island/mod.rs") names.add(LABEL);
  const owner = path.startsWith("island/") && path.split("/").length === 2 ? "(?:island|super)" : "island";
  const imported = new RegExp(`\\b${owner}::(?:\\{([^{}]*)\\}|(${LABEL}(?:\\s+as\\s+\\w+)?))`, "g");
  for (const [statement] of source.matchAll(/\buse\s+[^;]+;/g)) {
    for (const [, grouped, single] of statement.matchAll(imported)) {
      for (const part of (grouped ?? single).split(",")) {
        const found = /^\s*WINDOW_LABEL(?:\s+as\s+(\w+))?\s*$/.exec(part);
        if (found) names.add(found[1] ?? LABEL);
      }
    }
  }
  for (const [, name] of source.matchAll(/\bconst\s+(\w+)\s*:\s*&(?:'static\s+)?str\s*=\s*(?:"main"|(?:crate::)?island::WINDOW_LABEL)\s*;/g)) names.add(name);
  return names;
}

export function findIslandSends(path, source) {
  const names = islandNames(path, source);
  const inIsland = path.startsWith("island/") && path.split("/").length === 2;
  const isIsland = (target) => {
    if (target === '"main"' || /^(?:crate::)?island::WINDOW_LABEL$/.test(target)) return true;
    if (target === `super::${LABEL}`) return inIsland;
    return names.has(target);
  };
  const targets = [
    ...source.matchAll(/\bemit_to\(\s*([\w:"]+)\s*,/g),
    ...source.matchAll(/\bTarget::Window\(\s*([\w:"]+)\s*\)/g),
  ];
  return {
    direct: targets.filter(([, target]) => isIsland(target)).length,
    pushes: [...source.matchAll(/\bentry::tell\b|\bentry::\{[^}]*\btell\b/g)].length,
  };
}

export function compare(found, allowlist) {
  const errors = [];
  for (const [kind, listed] of [["direct", allowlist.direct ?? {}], ["pushes", allowlist.pushes ?? {}]]) {
    for (const [path, counts] of Object.entries(found)) {
      if (!counts[kind] || Object.hasOwn(listed, path)) continue;
      errors.push(
        kind === "direct"
          ? `${path}: 直接往岛窗口发事件。打开页面或执行用户操作用 island::entry::open，给岛看的数据用 island::entry::tell。`
          : `${path}: 新用了 island::entry::tell。它只用于岛不在时可以丢掉的数据推送；确认后写进 ${ALLOWLIST} 的 pushes 并说明原因。`,
      );
    }
    for (const [path, reason] of Object.entries(listed)) {
      if (!found[path]?.[kind]) errors.push(`${ALLOWLIST} 的 ${kind} 里 ${path} 已经用不到，删掉这一条。`);
      else if (!String(reason).trim()) errors.push(`${ALLOWLIST} 的 ${kind} 里 ${path} 没写原因。`);
    }
  }
  return errors;
}

export function scan(root, prefix = "") {
  const found = {};
  for (const entry of readdirSync(root, { recursive: true, withFileTypes: true })) {
    if (!entry.isFile() || !entry.name.endsWith(".rs")) continue;
    const full = join(entry.parentPath, entry.name);
    const path = relative(root, full).split(sep).join("/");
    if (path === ENTRY_FILE) continue;
    const counts = findIslandSends(path, readFileSync(full, "utf8"));
    if (counts.direct || counts.pushes) found[`${prefix}${path}`] = counts;
  }
  return found;
}

export function check(repo) {
  const allowlist = JSON.parse(readFileSync(join(repo, "scripts", "check", ALLOWLIST), "utf8"));
  const found = { ...scan(join(repo, ...SCAN_ROOT.split("/"))), ...scan(join(repo, ...KERNEL_ROOT.split("/")), KERNEL_PREFIX) };
  return compare(found, allowlist);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const errors = check(join(dirname(fileURLToPath(import.meta.url)), "..", ".."));
  for (const error of errors) console.error(error);
  if (errors.length) process.exit(1);
  console.log("岛窗口事件：Rust 里没有绕过统一入口的发送");
}
