import { readFileSync } from "node:fs";
import { join } from "node:path";

export const TAURI_DIR = "src/desktop/tauri";
export const SHELL_SOURCE = `${TAURI_DIR}/src`;
const NOT_FUYU_CODE = new Set(["plugin-base", "plugin-base-macros"]);

export function workspaceMembers(root) {
  let text = "";
  try {
    text = readFileSync(join(root, TAURI_DIR, "Cargo.toml"), "utf8");
  } catch {
    return [];
  }
  const members = /^\s*members\s*=\s*\[([^\]]*)\]/m.exec(text.slice(text.indexOf("[workspace]")))?.[1] ?? "";
  return [...members.matchAll(/"([^"]+)"/g)].map((match) => match[1]).filter((member) => member !== ".");
}

export function crateSources(root, { fuyuOnly = false } = {}) {
  return workspaceMembers(root)
    .filter((member) => !fuyuOnly || !NOT_FUYU_CODE.has(member.split("/").pop()))
    .map((member) => `${TAURI_DIR}/${member}/src`);
}

export const rustSourceRoots = (root, options) => [SHELL_SOURCE, ...crateSources(root, options)];

export function sourceOwner(file) {
  const crate = /^src\/desktop\/tauri\/(crates\/[^/]+)\/src\/(.+)$/.exec(file);
  if (crate) return { crate: crate[1], inside: crate[2] };
  if (file.startsWith(`${SHELL_SOURCE}/`)) return { crate: ".", inside: file.slice(SHELL_SOURCE.length + 1) };
  return null;
}

export function moduleOf(inside) {
  const [first] = inside.split("/");
  return first.replace(/\.rs$/, "").replace(/_tests$/, "");
}
