import { spawn } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { orphaned } from "./ancestors.mjs";
import { DEFAULT_IDLE_TIMEOUT_SEC, encodedCommand, followJob, jobScript } from "./remote.mjs";
import { takeLease } from "./ssh-options.mjs";
import { backoff, connection, isTransient, REFUSED, RETRY_PATIENCE_MS, statusNaps } from "./ssh-retry.mjs";

const PARENT_POLL_MS = 500;
const DRAIN_MS = 1000;
const QUICK_CANCEL_MS = 15_000;
const HERE = path.dirname(fileURLToPath(import.meta.url));
const { host, root, id, idleTimeoutSec = DEFAULT_IDLE_TIMEOUT_SEC, patience = RETRY_PATIENCE_MS, watch, report } = JSON.parse(process.argv[2]);
const body = readFileSync(path.join(HERE, "remote-job.ps1"), "utf8").replace(/^\uFEFF/, "");
let child = null;
let stop = false;
let wake = () => {};
const link = connection();
let release = takeLease(link.options);
process.on("exit", () => release());

function rotate() {
  release();
  link.rotate();
  release = takeLease(link.options);
}

const pause = (ms) => new Promise((resolve) => {
  const timer = setTimeout(resolve, ms);
  wake = () => {
    clearTimeout(timer);
    resolve();
  };
});

function call(step, extra = {}, { forward = false, shielded = false, limit = 0 } = {}) {
  return new Promise((resolve) => {
    const script = encodedCommand(jobScript({ step, root, id, ...extra }, body));
    const started = spawn("ssh", ["-n", ...link.options, host, script], { stdio: ["ignore", "pipe", "pipe"], detached: shielded });
    if (!shielded) child = started;
    const deadline = limit ? setTimeout(() => started.kill(), limit) : null;
    let bytes = 0;
    let text = "";
    let errors = "";
    started.stdout.on("data", (chunk) => {
      bytes += chunk.length;
      if (forward) process.stdout.write(chunk);
      else text += chunk.toString("utf8");
    });
    started.stderr.on("data", (chunk) => {
      errors += chunk.toString("utf8");
      if (forward) process.stderr.write(chunk);
    });
    let settled = false;
    const finish = (code) => {
      if (settled) return;
      settled = true;
      clearTimeout(deadline);
      started.stdout.destroy();
      started.stderr.destroy();
      if (code !== 0 && isTransient(errors)) rotate();
      resolve({ code: code ?? 255, bytes, text, errors });
    };
    started.on("error", (error) => {
      errors = error.message;
      finish(255);
    });
    started.on("exit", (code) => setTimeout(finish, DRAIN_MS, code));
    started.on("close", finish);
  });
}

function onSignal() {
  if (stop) return;
  stop = true;
  child?.kill();
  wake();
}
for (const stream of [process.stdout, process.stderr]) stream.on("error", () => {});
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, onSignal);
const parentGone = () => !stop && orphaned(watch) && onSignal();
setInterval(parentGone, PARENT_POLL_MS);

async function persist(step, retriable, { within = RETRY_PATIENCE_MS, what }) {
  const next = backoff({ patience: within });
  let naps = null;
  for (;;) {
    const result = await call(step, {}, { shielded: true });
    const wait = result.code !== 0 && retriable(result) ? next() : null;
    if (wait === null) return result;
    naps ??= statusNaps({ what, patience: within });
    for (const nap of naps(wait)) {
      await pause(nap);
      if (!retriable(result)) return result;
    }
  }
}

const cancel = async () => (await persist("cancel", () => true, { what: `取消还没送到 ${host}，继续重试` })).code === 0;

if (orphaned(watch)) process.exit(130);
const launched = await persist("start", (result) => !stop && isTransient(result.errors), { within: patience, what: `${host} ${REFUSED}` });
if (launched.code !== 0) {
  const cancelled = (await call("cancel", {}, { shielded: true, limit: QUICK_CANCEL_MS })).code === 0;
  if (!cancelled) console.log(`[heavy:remote] 没确认 ${host} 上的任务起没起来，取消也没送到；起来了的话日志在 ${host}:${root}/out/${id}.log`);
  if (stop) process.exit(130);
  writeFileSync(report, JSON.stringify({ failure: launched.errors || launched.text || `ssh 退出码 ${launched.code}`, transient: isTransient(launched.errors) }));
  process.exit(1);
}

const code = await followJob({
  follow: (offset) => call("follow", { offset, idleTimeoutSec }, { forward: true }),
  status: async () => {
    const result = await call("status");
    if (result.code !== 0) return null;
    try {
      return JSON.parse(result.text.trim().split("\n").pop());
    } catch {
      return null;
    }
  },
  cancel,
  stopped: () => stop,
  wait: pause,
  host,
  where: `${host}:${root}/out/${id}.log`,
  idleTimeout: idleTimeoutSec * 1000,
});
process.exit(code);
