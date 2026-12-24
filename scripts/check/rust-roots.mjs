import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

export const TAURI_DIR = "src/desktop/tauri";
export const SHELL_SOURCE = `${TAURI_DIR}/src`;
export const NEXT_DIR = "src/fuyu";
export const APP_DIR = `${NEXT_DIR}/app`;
const NOT_FUYU_CODE = new Set(["plugin-base", "plugin-base-macros"]);

const workspace = (name, dir) => ({ name, dir, manifest: `${dir}/Cargo.toml`, lock: `${dir}/Cargo.lock`, target: `${dir}/target` });

export const RUST_WORKSPACES = [workspace("desktop", TAURI_DIR), workspace("next", NEXT_DIR), workspace("app", APP_DIR)];

export function workspaceAt(file) {
  const path = `/${String(file).replaceAll("\\", "/")}/`;
  const nested = [...RUST_WORKSPACES].sort((a, b) => b.dir.length - a.dir.length);
  for (const found of nested) {
    const at = path.lastIndexOf(`/${found.dir}/`);
    if (at !== -1) return { workspace: found, root: path.slice(1, at) };
  }
  return null;
}

function directories(dir) {
  try {
    return readdirSync(dir, { withFileTypes: true }).filter((entry) => entry.isDirectory()).map((entry) => entry.name).sort();
  } catch {
    return [];
  }
}

function expandMember(base, pattern) {
  if (!pattern.includes("*")) return [pattern];
  let found = [""];
  for (const part of pattern.split("/")) {
    found = found.flatMap((prefix) => {
      const names = part === "*" ? directories(join(base, prefix)) : [part];
      return names.map((name) => (prefix ? `${prefix}/${name}` : name));
    });
  }
  return found.filter((member) => existsSync(join(base, member, "Cargo.toml")));
}

export function workspaceMembers(root, dir = TAURI_DIR) {
  let text = "";
  try {
    text = readFileSync(join(root, dir, "Cargo.toml"), "utf8");
  } catch {
    return [];
  }
  const members = /^\s*members\s*=\s*\[([^\]]*)\]/m.exec(text.slice(text.indexOf("[workspace]")))?.[1] ?? "";
  return [...members.matchAll(/"([^"]+)"/g)]
    .map((match) => match[1])
    .filter((member) => member !== ".")
    .flatMap((member) => expandMember(join(root, dir), member));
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
