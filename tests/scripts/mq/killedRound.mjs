import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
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

export async function killBeforeMainMoves(dir, script) {
  const before = head(dir);
  const [reached, go] = ["reached", "go"].map((name) => path.join(path.dirname(dir), name));
  const [flag, wait] = [reached, go].map((file) => file.replaceAll("\\", "/"));
  const unhook = addHook(dir, "reference-transaction", `[ "$1" = prepared ] && grep -q " refs/heads/main$" || exit 0\n: > "${flag}"\nwhile [ ! -e "${wait}" ]; do sleep 0.1; done\nexit 1`);
  const child = spawn(process.execPath, ["--input-type=module", "-e", script], { stdio: "ignore" });
  let running = true;
  const gone = new Promise((resolve) => child.once("exit", resolve)).then(() => {
    running = false;
  });
  try {
    while (running && !existsSync(reached)) await sleep(50);
  } finally {
    child.kill("SIGKILL");
    await gone;
    writeFileSync(go, "");
    const locks = ["HEAD.lock", "refs/heads/main.lock"].map((name) => path.join(dir, ".git", name));
    for (let left = 100; left && locks.some((lock) => existsSync(lock)); left -= 1) await sleep(50);
    for (const lock of locks) rmSync(lock, { force: true });
    unhook();
    for (const file of [reached, go]) rmSync(file, { force: true });
  }
  assert.equal(head(dir), before, "main had not moved when the process was killed");
}

export async function dieBeforeReplacing(dir, file, script) {
  const dying = `const fs = (await import("node:fs")).default; const real = fs.renameSync; fs.renameSync = (from, to) => (String(to).endsWith(${JSON.stringify(file)}) ? process.exit(9) : real(from, to)); (await import("node:module")).syncBuiltinESMExports(); ${script}`;
  const child = spawn(process.execPath, ["--input-type=module", "-e", dying], { stdio: "ignore" });
  assert.equal(await new Promise((resolve) => child.once("exit", resolve)), 9, "the process ended before it replaced the file");
}
