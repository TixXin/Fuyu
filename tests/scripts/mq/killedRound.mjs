import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { head } from "./twoMachines.mjs";

const PEER = new URL("../../../scripts/mq/peer.mjs", import.meta.url).href;
export const runPeer = (dir, dispatch) => `const { peerSync } = await import(${JSON.stringify(PEER)}); peerSync({ cwd: ${JSON.stringify(dir)}, env: { FUYU_DISPATCH_DIR: ${JSON.stringify(dispatch)} }, wakeWith: { byId: () => ({ ok: true, via: "test" }) }, notifyUser: () => {} });`;
export const runFollow = (dir, target) => `const { follow } = await import(${JSON.stringify(PEER)}); follow(${JSON.stringify(dir)}, { target: ${JSON.stringify(target)}, claims: [] });`;

export async function killWhileWriting(dir, script) {
  const before = head(dir);
  const [hook, lock] = ["hooks/reference-transaction", "index.lock"].map((name) => path.join(dir, ".git", name));
  mkdirSync(path.dirname(hook), { recursive: true });
  writeFileSync(hook, `#!/bin/sh\n[ "$1" = committed ] && grep -q " refs/heads/main$" && : > "${lock.replaceAll("\\", "/")}"\nexit 0\n`, { mode: 0o755 });
  const child = spawn(process.execPath, ["--input-type=module", "-e", script], { stdio: "ignore" });
  let running = true;
  const gone = new Promise((resolve) => child.once("exit", resolve)).then(() => {
    running = false;
  });
  try {
    while (running && !(existsSync(lock) && head(dir) !== before)) await sleep(50);
  } finally {
    child.kill("SIGKILL");
    await gone;
    for (const file of [hook, lock]) rmSync(file, { force: true });
  }
  assert.notEqual(head(dir), before, "main moved before the process was killed");
}

export function addHook(dir, name, body) {
  const file = path.join(dir, ".git", "hooks", name);
  mkdirSync(path.dirname(file), { recursive: true });
  writeFileSync(file, `#!/bin/sh\n${body}\n`, { mode: 0o755 });
  return () => rmSync(file, { force: true });
}

async function hookStopped(beat) {
  const seen = () => statSync(beat, { throwIfNoEntry: false })?.mtimeMs ?? 0;
  for (let last = seen(), quietSince = Date.now(); Date.now() - quietSince < 1_000; ) {
    await sleep(50);
    const now = seen();
    if (now !== last) [last, quietSince] = [now, Date.now()];
  }
}

export const refLocks = (dir) => ["HEAD.lock", "refs/heads/main.lock"].map((name) => path.join(dir, ".git", name));

export async function killBeforeMainMoves(dir, script, { gitDies = false } = {}) {
  const before = head(dir);
  const windows = process.platform === "win32";
  const reached = path.join(path.dirname(dir), "reached");
  const flag = reached.replaceAll("\\", "/");
  const unhook = addHook(dir, "reference-transaction", `[ "$1" = prepared ] && grep -q " refs/heads/main$" || exit 0\n: > "${flag}"\nwhile [ -e "${flag}" ]; do : > "${flag}.beat"; sleep 0.1; done\nexit 1`);
  const child = spawn(process.execPath, ["--input-type=module", "-e", script], { stdio: "ignore", detached: gitDies && !windows });
  let running = true;
  const gone = new Promise((resolve) => child.once("exit", resolve)).then(() => {
    running = false;
  });
  try {
    while (running && !existsSync(reached)) await sleep(50);
  } finally {
    if (gitDies && !windows) process.kill(-child.pid, "SIGKILL");
    else if (gitDies) spawnSync("taskkill", ["/PID", String(child.pid), "/T", "/F"], { stdio: "ignore" });
    else child.kill("SIGKILL");
    await gone;
    if (gitDies) await hookStopped(`${reached}.beat`);
    rmSync(reached, { force: true });
    if (!gitDies) {
      if (windows) for (const file of refLocks(dir)) rmSync(file, { force: true });
      else while (existsSync(refLocks(dir)[1])) await sleep(50);
    }
    unhook();
  }
  assert.equal(head(dir), before, "main had not moved when the process was killed");
}

export async function dieBeforeReplacing(dir, file, script) {
  const dying = `const fs = (await import("node:fs")).default; const real = fs.renameSync; fs.renameSync = (from, to) => (String(to).endsWith(${JSON.stringify(file)}) ? process.exit(9) : real(from, to)); (await import("node:module")).syncBuiltinESMExports(); ${script}`;
  const child = spawn(process.execPath, ["--input-type=module", "-e", dying], { stdio: "ignore" });
  assert.equal(await new Promise((resolve) => child.once("exit", resolve)), 9, "the process ended before it replaced the file");
}
