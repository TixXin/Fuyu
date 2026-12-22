import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { setTimeout as sleep } from "node:timers/promises";
import { commit, git, head, lines, status, text, twoMachines, write } from "./twoMachines.mjs";

const PEER = new URL("../../../scripts/mq/peer.mjs", import.meta.url).href;
const runPeer = (dir, dispatch) => `const { peerSync } = await import(${JSON.stringify(PEER)}); peerSync({ cwd: ${JSON.stringify(dir)}, env: { FUYU_DISPATCH_DIR: ${JSON.stringify(dispatch)} }, wake: () => ({ ok: true }), notifyUser: () => {} });`;
const runFollow = (dir, target) => `const { follow } = await import(${JSON.stringify(PEER)}); follow(${JSON.stringify(dir)}, { target: ${JSON.stringify(target)}, claims: [] });`;

async function killWhileWriting(dir, script) {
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

const incoming = (dir) => {
  commit(dir, "gone.txt", "will be deleted\n");
  return () => {
    commit(dir, "f.txt", lines({ 1: "incoming" }));
    commit(dir, "g.txt", "g incoming\n");
    commit(dir, "sub/new.txt", "new\n");
    git(["rm", "-q", "gone.txt"], dir);
    git(["commit", "-q", "-m", "delete gone.txt"], dir);
    return head(dir);
  };
};

const arrived = (dir) => {
  assert.equal(text(dir, "g.txt"), "g incoming\n");
  assert.equal(text(dir, "sub/new.txt"), "new\n");
  assert.equal(existsSync(path.join(dir, "gone.txt")), false);
};

test("a round killed after main moved is finished by the next one on this machine, uncommitted edits included", () => twoMachines(async ({ mac, win, dispatch, sync }) => {
  commit(win, "g.txt", "g\n");
  const send = incoming(win);
  sync();
  send();
  write(mac, "f.txt", lines({ 9: "someone is editing" }));
  await killWhileWriting(mac, runPeer(mac, dispatch));
  sync();
  arrived(mac);
  assert.equal(text(mac, "f.txt"), lines({ 1: "incoming", 9: "someone is editing" }));
  assert.equal(status(mac), "M f.txt");
}));

test("the other machine killed halfway is finished too, although both already have the same commit", () => twoMachines(async ({ mac, win, sync, said }) => {
  commit(mac, "g.txt", "g\n");
  const send = incoming(mac);
  sync();
  const target = send();
  git(["fetch", "-q", mac, `main:refs/remotes/peer/main`], win);
  write(win, "f.txt", lines({ 9: "someone is editing" }));
  await killWhileWriting(win, runFollow(win, target));
  assert.equal(head(win), head(mac));
  sync();
  arrived(win);
  assert.equal(text(win, "f.txt"), lines({ 1: "incoming", 9: "someone is editing" }));
  assert.equal(status(win), "M f.txt");
  assert.match(said.join("\n"), /对方上一轮写文件写到一半停了，已经补完/);
}));

test("files half written, already written or edited after the kill are told apart", () => twoMachines(async ({ mac, win, dispatch, sync }) => {
  commit(win, "g.txt", "g\n");
  commit(win, "h.txt", lines());
  commit(win, "i.txt", "i\n");
  commit(win, "swap", "file\n");
  const send = incoming(win);
  sync();
  commit(win, "h.txt", lines({ 2: "incoming" }));
  commit(win, "i.txt", "i incoming\n");
  git(["rm", "-q", "swap"], win);
  commit(win, "swap/x.txt", "x\n");
  send();
  write(mac, "f.txt", lines({ 9: "someone is editing" }));
  await killWhileWriting(mac, runPeer(mac, dispatch));
  write(mac, "g.txt", "g inc");
  write(mac, "sub/new.txt", "new\n");
  for (const file of ["i.txt", "swap"]) rmSync(path.join(mac, file));
  write(mac, "swap/x.txt", "x\n");
  write(mac, "h.txt", lines({ 10: "edited after the kill" }));
  sync();
  arrived(mac);
  assert.equal(text(mac, "f.txt"), lines({ 1: "incoming", 9: "someone is editing" }));
  assert.equal(text(mac, "i.txt") + text(mac, "swap/x.txt"), "i incoming\nx\n");
  assert.equal(text(mac, "h.txt"), lines({ 2: "incoming", 10: "edited after the kill" }));
  assert.equal(status(mac), "M f.txt\n M h.txt");
}));

test("an unfinished round that cannot be completed is reported, never called equal, and touches nothing", () => twoMachines(async ({ mac, win, dispatch, sync, said }) => {
  commit(win, "k.txt", lines());
  sync();
  commit(win, "f.txt", lines({ 1: "incoming" }));
  commit(win, "k.txt", lines({ 1: "incoming" }));
  write(mac, "k.txt", lines({ 9: "someone is editing" }));
  await killWhileWriting(mac, runPeer(mac, dispatch));
  write(mac, "f.txt", lines({ 1: "edited after the kill" }));
  assert.equal(sync().state, "blocked");
  assert.match(said.join("\n"), /写到一半停了.*f\.txt/);
  assert.equal(text(mac, "f.txt"), lines({ 1: "edited after the kill" }));
  write(mac, "f.txt", lines());
  assert.equal(sync().state, "same");
  assert.equal(text(mac, "f.txt"), lines({ 1: "incoming" }));
  assert.equal(text(mac, "k.txt"), lines({ 1: "incoming", 9: "someone is editing" }));
  assert.equal(status(mac), "M k.txt");
}));
