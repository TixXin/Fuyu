import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";

export const MOBILE_DEPS_STAMP = ".fuyu-mobile-deps.sha256";

export function mobileExpoTsconfigPath(root) {
  return path.join(root, "src", "mobile", "node_modules", "expo", "tsconfig.base.json");
}

export function mobileDepsStampPath(root) {
  return path.join(root, "src", "mobile", "node_modules", MOBILE_DEPS_STAMP);
}

const normalizeNewlines = (text) => text.replace(/\r\n/g, "\n");

export function mobileDepsHash({ lockfile = null, packageJson = null, workspace = null } = {}) {
  if (lockfile === null && packageJson === null && workspace === null) return null;
  const hash = createHash("sha256");
  for (const [label, value] of [["lockfile", lockfile], ["packageJson", packageJson], ["workspace", workspace]]) {
    hash.update(`${label}\0`);
    if (value !== null) hash.update(normalizeNewlines(String(value)));
    hash.update("\0");
  }
  return hash.digest("hex");
}

export function needsMobileInstall({ hasExpoTsconfig, expectedHash, installedHash }) {
  if (!hasExpoTsconfig) return true;
  if (expectedHash === null) return false;
  return String(installedHash ?? "").trim() !== expectedHash;
}

function readOptional(file, exists, read) {
  return exists(file) ? read(file) : null;
}

export function inspectMobileDeps(root, { exists = existsSync, read = (file) => readFileSync(file, "utf8") } = {}) {
  const mobileDir = path.join(root, "src", "mobile");
  const expectedHash = mobileDepsHash({
    lockfile: readOptional(path.join(mobileDir, "pnpm-lock.yaml"), exists, read),
    packageJson: readOptional(path.join(mobileDir, "package.json"), exists, read),
    workspace: readOptional(path.join(mobileDir, "pnpm-workspace.yaml"), exists, read),
  });
  const installedRaw = readOptional(mobileDepsStampPath(root), exists, read);
  const installedHash = installedRaw === null ? null : installedRaw.trim();
  const hasExpoTsconfig = exists(mobileExpoTsconfigPath(root));
  return {
    needed: needsMobileInstall({ hasExpoTsconfig, expectedHash, installedHash }),
    expectedHash,
    installedHash,
    hasExpoTsconfig,
  };
}

export function writeMobileDepsStamp(root, hash, { mkdir = mkdirSync, write = writeFileSync } = {}) {
  if (!hash) return false;
  const file = mobileDepsStampPath(root);
  mkdir(path.dirname(file), { recursive: true });
  write(file, `${hash}\n`, "utf8");
  return true;
}
