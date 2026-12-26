import { existsSync } from "node:fs";
import path from "node:path";
import { affectedPackages, CLI_DIR, COMPARED, nextPackages, packageField } from "../check/cargo-manifest.mjs";
import { APP_DIR, NEXT_DIR } from "../check/rust-roots.mjs";

const TOOLCHAIN = (file) => file === "rust-toolchain.toml" || file.startsWith(".cargo/");
const MAC_ONLY = /\/mac\.rs$|\/mac\//;
const MAC_PREFIXES = [`${CLI_DIR}/`, `${APP_DIR}/kit/`, `${APP_DIR}/render/`];

const NOTHING = { next: false, nextCompile: false, nextApp: false, nextAppMacos: false, nextCli: false, nextPlugins: "", nextPublish: "" };

export const isNextCode = (file) => file.startsWith(`${NEXT_DIR}/`) && !file.endsWith(".md");

const picks = (packages) => packages.map((found) => `-p ${found.name}`).sort().join(" ");
const isPlugin = (found) => found.dir.startsWith(`${NEXT_DIR}/plugins/`);
const isPublished = (found) => found.dir.startsWith(`${NEXT_DIR}/sdk/`) && packageField(found, "publish") !== false;

export function classifyNextScope(files, { full = false, root = process.cwd(), exists = existsSync, packages } = {}) {
  if (!exists(path.join(root, NEXT_DIR, "Cargo.toml"))) return NOTHING;
  const all = packages ?? nextPackages(root);
  if (full) {
    return { next: true, nextCompile: true, nextApp: true, nextAppMacos: true, nextCli: true, nextPlugins: picks(all.filter(isPlugin)), nextPublish: picks(all.filter(isPublished)) };
  }
  const changed = files.filter((file) => isNextCode(file) || TOOLCHAIN(file));
  if (!changed.length) return NOTHING;
  const toolchain = changed.some(TOOLCHAIN);
  const under = (prefix) => changed.some((file) => file.startsWith(prefix));
  const nextCompile = toolchain || changed.some((file) => !file.startsWith(`${APP_DIR}/`));
  return {
    next: true,
    nextCompile,
    nextApp: toolchain || under(`${APP_DIR}/`) || under(`${NEXT_DIR}/sdk/`),
    nextAppMacos: toolchain || changed.some((file) => MAC_ONLY.test(file) || MAC_PREFIXES.some((prefix) => file.startsWith(prefix))),
    nextCli: toolchain || under(`${CLI_DIR}/`) || changed.some((file) => COMPARED[file] === CLI_DIR),
    nextPlugins: picks(affectedPackages(changed, all).filter(isPlugin)),
    nextPublish: under(`${NEXT_DIR}/sdk/`) ? picks(all.filter(isPublished)) : "",
  };
}

export function formatNextOutputs(scope) {
  return [
    `next=${scope.next}`,
    `next_compile=${scope.nextCompile}`,
    `next_app=${scope.nextApp}`,
    `next_app_macos=${scope.nextAppMacos}`,
    `next_cli=${scope.nextCli}`,
    `next_plugins=${scope.nextPlugins}`,
    `next_publish=${scope.nextPublish}`,
  ].join("\n");
}
