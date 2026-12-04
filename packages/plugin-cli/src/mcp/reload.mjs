import { existsSync, utimesSync } from "node:fs";
import { join, resolve } from "node:path";
import { DEFAULT_OUT_DIR, build, readManifest, realPath } from "../build.mjs";
import { registerDevEntry } from "../dev.mjs";
import { devEntryOf } from "../data/inspect.mjs";
import { isAlive, readHostInfo } from "../devlog/inspect.mjs";
import { devLogFile, hostInfoFile, readDevLog } from "../devlog/read.mjs";
import { readLiveDiagnosis } from "../diag/read.mjs";

export const RELOAD_WAIT_MS = 20_000;
export const RELOAD_WAIT_LIMIT = 120_000;
export const WAITING_GRACE_MS = 1500;
export const UNKNOWN_HOST_WAIT_MS = 10_000;
export const DIAGNOSIS_WAIT_MS = 1000;
const DONE = new Set(["running", "failed", "disabled"]);
const SETTLED = new Set([...DONE, "waiting"]);

export class FuyuNotRunning extends Error {
  constructor(message) {
    super(message);
    this.name = "FuyuNotRunning";
  }
}

export function hostAlive(dataDir, alive = isAlive) {
  const host = readHostInfo(dataDir);
  return Number.isInteger(host?.pid) && alive(host.pid);
}

function liveState(dataDir, id, alive) {
  return readLiveDiagnosis(dataDir, { alive })?.plugins.find((item) => item.id === id)?.state ?? null;
}

function sleep(ms) {
  return new Promise((done) => setTimeout(done, ms));
}

async function diagnosed({ dataDir, id, state, pollMs, alive }) {
  const deadline = Date.now() + DIAGNOSIS_WAIT_MS;
  while (liveState(dataDir, id, alive) !== state && Date.now() < deadline) await sleep(pollMs);
}

async function waitForOutcome({ dataDir, id, since, waitMs, pollMs, alive }) {
  const file = devLogFile(dataDir, id);
  const deadline = Date.now() + waitMs;
  let waitingSince = null;
  let reloadedAt = null;
  for (;;) {
    const records = readDevLog(file).filter((record) => record.at >= since);
    const status = records.findLast((record) => record.kind === "status" && SETTLED.has(record.state));
    reloadedAt ??= records.find((record) => record.kind === "reload")?.at ?? null;
    let state = status?.state ?? null;
    if (!state && reloadedAt !== null && Date.now() - reloadedAt >= WAITING_GRACE_MS) state = liveState(dataDir, id, alive);
    if (state === "waiting") waitingSince ??= Date.now();
    else waitingSince = null;
    if (DONE.has(state) || (waitingSince !== null && Date.now() - waitingSince >= WAITING_GRACE_MS)) {
      await diagnosed({ dataDir, id, state, pollMs, alive });
      return { state, settled: true };
    }
    if (Date.now() >= deadline) return { state: state ?? liveState(dataDir, id, alive), settled: false, reloaded: reloadedAt !== null };
    await sleep(pollMs);
  }
}

function touch(file) {
  if (!existsSync(file)) return false;
  const now = new Date();
  utimesSync(file, now, now);
  return true;
}

export async function reloadPlugin(dir, { dataDir, build: rebuild = true, outDir, waitMs = RELOAD_WAIT_MS, pollMs = 100, alive = isAlive, onBuilt } = {}) {
  const root = realPath(resolve(dir));
  const id = String(readManifest(root).name ?? "");
  const ymlFile = join(dataDir, "plugins.yml");
  const since = Date.now();
  let built = null;
  let target = realPath(resolve(root, outDir ?? DEFAULT_OUT_DIR));
  if (rebuild) {
    built = await build(root, { allowExperimental: true, sourceMap: true, outDir: target });
    target = built.outDir;
    onBuilt?.(built);
  } else if (!existsSync(join(target, "package.json"))) {
    throw new Error(`no build in ${target}: reload with the build on, or run fuyu-plugin build first`);
  }
  const entry = devEntryOf(ymlFile, id);
  const registered = entry?.source === "dev" && !entry.disabled && typeof entry.path === "string" && realPath(resolve(dataDir, entry.path)) === target;
  const running = hostAlive(dataDir, alive);
  if (!running && registered) {
    throw new FuyuNotRunning(`${built ? `built ${id} into ${target}, but ` : ""}Fuyu is not running (no live plugin host in ${hostInfoFile(dataDir)}): start Fuyu, which loads the plugin as it starts, then check it with diag and logs`);
  }
  if (registered) touch(join(target, "package.json"));
  else registerDevEntry(ymlFile, id, target);
  const waited = running ? waitMs : Math.min(waitMs, UNKNOWN_HOST_WAIT_MS);
  const outcome = await waitForOutcome({ dataDir, id, since, waitMs: waited, pollMs, alive });
  if (!outcome.settled && !outcome.state && !hostAlive(dataDir, alive)) {
    throw new FuyuNotRunning(`registered ${id} in ${ymlFile}, but no running Fuyu picked it up within ${Math.round(waited / 1000)} s: start Fuyu (it loads the plugin as it starts), or update it if it is older than the versions that write development logs`);
  }
  return { id, built: Boolean(built), outDir: target, registered: !registered, since, warnings: built?.warnings ?? [], ...outcome };
}
