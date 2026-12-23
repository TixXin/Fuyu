import { lstatSync, mkdirSync, readdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { threadId } from "node:worker_threads";

export const STALE_TEMP_MAX_AGE_MS = 60 * 60 * 1000;

let writeSeq = threadId * 1_000_000;

function escapeRegExp(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

export function tempNamePattern(baseName) {
  return new RegExp(`^${escapeRegExp(baseName)}\\.\\d+(?:\\.\\d+)?\\.tmp$`);
}

export function pruneStaleTempsSync(file, { maxAgeMs = STALE_TEMP_MAX_AGE_MS, now = Date.now } = {}) {
  if (typeof file !== "string" || !file) return 0;
  const dir = dirname(file);
  const pattern = tempNamePattern(basename(file));
  let names;
  try {
    names = readdirSync(dir);
  } catch {
    return 0;
  }
  const cutoff = now() - maxAgeMs;
  let removed = 0;
  for (const name of names) {
    if (!pattern.test(name)) continue;
    const candidate = join(dir, name);
    try {
      const stat = lstatSync(candidate);
      if (!stat.isFile() || stat.mtimeMs >= cutoff) continue;
      rmSync(candidate, { force: true });
      removed += 1;
    } catch {
      continue;
    }
  }
  return removed;
}

export function writeFileAtomicSync(file, text) {
  mkdirSync(dirname(file), { recursive: true });
  const temp = `${file}.${process.pid}.${++writeSeq}.tmp`;
  try {
    writeFileSync(temp, text);
    renameSync(temp, file);
  } catch (error) {
    try {
      rmSync(temp, { force: true });
    } catch {
      undefined;
    }
    throw error;
  }
}
