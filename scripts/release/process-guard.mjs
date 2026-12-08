import { spawnSync } from "node:child_process";
import { Worker } from "node:worker_threads";

export const DEFAULT_PREFETCH_TIMEOUT_MS = 60 * 60_000;
export const DEFAULT_PARENT_POLL_MS = 2000;

export function readPositiveInt(value, fallback) {
  const parsed = Number(value);
  return Number.isInteger(parsed) && parsed > 0 ? parsed : fallback;
}

export function processAlive(pid) {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error.code === "EPERM";
  }
}

export function killProcessTree(pid) {
  if (!Number.isInteger(pid) || pid <= 0) return;
  if (process.platform === "win32") {
    spawnSync("taskkill", ["/PID", String(pid), "/T", "/F"], { stdio: "ignore", windowsHide: true });
    try {
      process.kill(pid, "SIGKILL");
    } catch {}
    return;
  }
  for (const signal of ["SIGTERM", "SIGKILL"]) {
    try {
      process.kill(-pid, signal);
    } catch {}
    try {
      process.kill(pid, signal);
    } catch {}
  }
}

const GUARD_WORKER_SOURCE = `
const { spawnSync } = require("node:child_process");
const { writeSync } = require("node:fs");
const { workerData } = require("node:worker_threads");

const { targetPid, parentPid, timeoutMs, pollMs, platform } = workerData;
const deadline = Number.isFinite(timeoutMs) && timeoutMs > 0 ? Date.now() + timeoutMs : Infinity;

function alive(pid) {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error.code === "EPERM";
  }
}

function terminate(reason) {
  try { writeSync(2, reason + "\\n"); } catch {}
  if (platform === "win32") {
    spawnSync("taskkill", ["/PID", String(targetPid), "/T", "/F"], { stdio: "ignore", windowsHide: true });
  } else {
    try { process.kill(-targetPid, "SIGKILL"); } catch {}
    try { process.kill(targetPid, "SIGKILL"); } catch {}
  }
  process.exit(124);
}

function check() {
  if (parentPid > 0 && !alive(parentPid)) {
    terminate("Prefetch stopped: parent process " + parentPid + " exited.");
  }
  if (Date.now() >= deadline) {
    terminate("Prefetch stopped: timed out after " + timeoutMs + "ms.");
  }
}

check();
setInterval(check, Math.max(25, Number(pollMs) || 2000));
`;

export function startExitGuard({ timeoutMs = DEFAULT_PREFETCH_TIMEOUT_MS, parentPid = 0, pollMs = DEFAULT_PARENT_POLL_MS } = {}) {
  const hasTimeout = Number.isFinite(timeoutMs) && timeoutMs > 0;
  const hasParent = Number.isInteger(parentPid) && parentPid > 0;
  if (!hasTimeout && !hasParent) return { stop: async () => {} };
  const worker = new Worker(GUARD_WORKER_SOURCE, {
    eval: true,
    workerData: {
      targetPid: process.pid,
      parentPid: hasParent ? parentPid : 0,
      timeoutMs: hasTimeout ? timeoutMs : 0,
      pollMs,
      platform: process.platform,
    },
  });
  worker.unref();
  return {
    stop: async () => {
      try {
        await worker.terminate();
      } catch {}
    },
  };
}
