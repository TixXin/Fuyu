import { mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import path from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { alive } from "../heavy/queue.mjs";

const POLL_MS = 5_000;
const HEARTBEAT_MS = 30_000;
const ABANDONED_MS = 10_000;
const CONTENDED = new Set(["EEXIST", "EPERM", "EBUSY"]);
const SIGNAL_EXITS = { SIGHUP: 129, SIGINT: 130, SIGTERM: 143 };

export const verifyLockFile = (common) => path.join(common, "fuyu-verify.lock");
export const verifyWaitersDir = (file) => `${file}.waiters`;
export const VERIFY_SUPERSEDED_EXIT = 3;

function readHolder(file) {
  try {
    return JSON.parse(readFileSync(file, "utf8"));
  } catch {
    return null;
  }
}

function drop(file) {
  try {
    rmSync(file, { force: true });
    return true;
  } catch {
    return false;
  }
}

function abandoned(file) {
  try {
    return Date.now() - statSync(file).mtimeMs > ABANDONED_MS;
  } catch {
    return false;
  }
}

function stale(file, isAlive) {
  const holder = readHolder(file);
  return holder ? !isAlive(holder.pid) : abandoned(file);
}

function clearStale(file, isAlive) {
  const guard = `${file}.takeover`;
  try {
    writeFileSync(guard, String(process.pid), { flag: "wx" });
  } catch (error) {
    if (!CONTENDED.has(error.code)) throw error;
    if (abandoned(guard)) drop(guard);
    return;
  }
  try {
    if (stale(file, isAlive)) drop(file);
  } finally {
    drop(guard);
  }
}

export function takeVerifyLock({ file, sha, isAlive = alive, now = Date.now, pid = process.pid }) {
  const me = { pid, sha, since: now() };
  const release = () => {
    const holder = readHolder(file);
    return holder?.pid === me.pid && holder.since === me.since && drop(file);
  };
  for (let attempt = 0; attempt < 2; attempt += 1) {
    try {
      writeFileSync(file, JSON.stringify(me), { flag: "wx" });
      return { ok: true, release };
    } catch (error) {
      if (!CONTENDED.has(error.code)) throw error;
    }
    if (!stale(file, isAlive)) break;
    clearStale(file, isAlive);
  }
  return { ok: false, holder: readHolder(file) };
}

function holderLine(holder, elapsed, at) {
  const ran = Number.isFinite(holder?.since) ? elapsed(at - holder.since) : "?";
  return `pid ${holder?.pid ?? "?"} 在验 ${String(holder?.sha ?? "?").slice(0, 9)}，跑了 ${ran}`;
}

export function verifyBusyNote(holder, { file, elapsed, at = Date.now(), piggyback = false }) {
  const extra = piggyback
    ? `它验的更新提交已包含当前提交，搭车等它结束并直接复用结果（通过后无需重跑）。`
    : `验证目录同一时间只给一个验证用，这次排队，等它结束自己开始，不用重跑。`;
  return [
    `[verify] 已经有一个验证在跑：${holderLine(holder, elapsed, at)}。${extra}`,
    `  那个进程号其实不是 mq:verify（比如被别的程序占了）时，删掉 ${file} 就会接着跑。`,
  ].join("\n");
}

function supersededNote(sha, newer) {
  const tip = String(newer.sha).slice(0, 9);
  return [
    `[verify] ${String(sha).slice(0, 9)} 已被 ${tip} 取代：排队中的 pid ${newer.pid} 要验的提交包含它，也覆盖这次要跑的步骤，这次不验了（退出码 ${VERIFY_SUPERSEDED_EXIT}）。`,
    `  等那边验完，用 pnpm mq:land --yes --upto ${tip} 一起带走。`,
  ].join("\n");
}

function coversSteps(candidateSteps, requiredSteps) {
  if (!Array.isArray(requiredSteps) || requiredSteps.length === 0) return true;
  if (!Array.isArray(candidateSteps) || candidateSteps.length === 0) return false;
  return requiredSteps.every((step) => candidateSteps.includes(step));
}

function registerWaiter(file, { pid, sha, steps, since }) {
  const dir = verifyWaitersDir(file);
  const waiterFile = path.join(dir, `${pid}.json`);
  try {
    mkdirSync(dir, { recursive: true });
    writeFileSync(waiterFile, JSON.stringify({ pid, sha, steps: Array.isArray(steps) ? steps : null, since }));
  } catch {
    return () => {};
  }
  return () => drop(waiterFile);
}

export function findNewerWaiter({ file, pid, sha, steps, isAlive = alive, isDescendant = null }) {
  if (!isDescendant || !sha) return null;
  const dir = verifyWaitersDir(file);
  let names;
  try {
    names = readdirSync(dir);
  } catch {
    return null;
  }
  let best = null;
  for (const name of names) {
    if (!name.endsWith(".json")) continue;
    const entryPath = path.join(dir, name);
    const entry = readHolder(entryPath);
    if (!entry || !Number.isInteger(entry.pid)) {
      if (abandoned(entryPath)) drop(entryPath);
      continue;
    }
    if (!isAlive(entry.pid)) {
      drop(entryPath);
      continue;
    }
    if (entry.pid === pid || !entry.sha || entry.sha === sha) continue;
    if (!coversSteps(entry.steps, steps)) continue;
    if (!isDescendant(entry.sha)) continue;
    if (!best || (entry.since ?? 0) > (best.since ?? 0)) best = entry;
  }
  return best;
}

export async function waitForVerifyLock({ file, sha, steps = null, elapsed, log = console.log, sleep = delay, now = Date.now, pollMs = POLL_MS, heartbeatMs = HEARTBEAT_MS, shouldSkip = null, isDescendant = null, ...taker }) {
  const start = now();
  const pid = taker.pid ?? process.pid;
  const isAlive = taker.isAlive ?? alive;
  let announced = null;
  let lastBeat = start;
  let unregister = null;
  const ensureWaiter = () => {
    if (!unregister) unregister = registerWaiter(file, { pid, sha, steps, since: start });
  };
  try {
    for (;;) {
      const skipBefore = shouldSkip?.();
      if (skipBefore) {
        log(skipBefore);
        return null;
      }
      const lockFree = !readHolder(file) || stale(file, isAlive);
      const newer = lockFree ? findNewerWaiter({ file, pid, sha, steps, isAlive, isDescendant }) : null;
      if (newer) {
        log(supersededNote(sha, newer));
        return { supersededBy: newer.sha };
      }
      const taken = takeVerifyLock({ file, sha, pid, isAlive, now, ...taker });
      if (taken.ok) {
        const skipNote = shouldSkip?.();
        if (skipNote) {
          taken.release();
          log(skipNote);
          return null;
        }
        if (announced !== null) log(`[verify] 前面的验证结束了，排了 ${elapsed(now() - start)}，现在开始。`);
        return taken.release;
      }
      ensureWaiter();
      const skipNote = shouldSkip?.();
      if (skipNote) {
        log(skipNote);
        return null;
      }
      const key = `${taken.holder?.pid}:${taken.holder?.since}`;
      if (key !== announced) {
        const piggyback = Boolean(taken.holder?.sha && isDescendant?.(taken.holder.sha));
        log(verifyBusyNote(taken.holder, { file, elapsed, at: now(), piggyback }));
        announced = key;
        lastBeat = now();
      } else if (now() - lastBeat >= heartbeatMs) {
        log(`  … 排队 ${elapsed(now() - start)} · ${holderLine(taken.holder, elapsed, now())}`);
        lastBeat = now();
      }
      await sleep(pollMs);
    }
  } finally {
    unregister?.();
  }
}

export function releaseOnExit(release, proc = process) {
  const handlers = Object.entries(SIGNAL_EXITS).map(([signal, code]) => [signal, () => proc.exit(code)]);
  proc.once("exit", release);
  for (const [signal, handler] of handlers) proc.once(signal, handler);
  return () => {
    release();
    proc.off("exit", release);
    for (const [signal, handler] of handlers) proc.off(signal, handler);
  };
}
