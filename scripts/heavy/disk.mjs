import { existsSync, readdirSync } from "node:fs";
import path from "node:path";
import { TARGET_ROOT_ENV } from "../build/build-dirs.mjs";
import { freeBytes, LOW_FREE_BYTES, mainTargets, sizeOf } from "../build/prune-build-cache.mjs";

const GB = 1024 ** 3;
export const STOP_FREE_BYTES = 10 * GB;
const DEV_BUILD = /(^|[\\/])scripts[\\/]next[\\/]dev\.mjs$/;

export function compilesHere(command, { pool }, env = process.env) {
  if (env[TARGET_ROOT_ENV]?.trim()) return false;
  return pool === "rust" || command.some((word) => DEV_BUILD.test(String(word)));
}

export function freeSpaceAt(dir) {
  let at = path.resolve(dir);
  while (!existsSync(at) && path.dirname(at) !== at) at = path.dirname(at);
  return freeBytes(at);
}

export function biggestBuildDirs(targets = mainTargets(), count = 3) {
  return targets
    .flatMap(({ name, target }) => (existsSync(target) ? readdirSync(target, { withFileTypes: true }) : [])
      .filter((entry) => entry.isDirectory())
      .map((entry) => ({ name: `${name}/${entry.name}`, bytes: sizeOf(path.join(target, entry.name)) })))
    .sort((a, b) => b.bytes - a.bytes)
    .slice(0, count);
}

function biggestNote(biggest) {
  try {
    const dirs = biggest().map(({ name, bytes }) => `${name}（${(bytes / GB).toFixed(1)} GB）`);
    return dirs.length ? `编译目录里占得最多的是 ${dirs.join("、")}。` : "";
  } catch {
    return "";
  }
}

export function makeRoom(dir, { clean, log, freeSpace = freeSpaceAt, biggest = biggestBuildDirs }) {
  if (freeSpace(dir) >= LOW_FREE_BYTES) return true;
  clean();
  const left = freeSpace(dir);
  if (left >= STOP_FREE_BYTES) return true;
  log(`[heavy] 硬盘只剩 ${(left / GB).toFixed(1)} GB，清过旧的编译结果还是不到 ${STOP_FREE_BYTES / GB} GB，这次没编：写满时编译器会写出残缺的程序，却照样报成功。${biggestNote(biggest)}腾出空间再跑。`);
  return false;
}
