import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { answerLine, firstReason, parsePeer, readAnswer, unreachable } from "../../../scripts/mq/peerLink.mjs";
import { noteTrouble, remakeCommand } from "../../../scripts/mq/peerReport.mjs";
import { commit, git, twoMachines } from "./twoMachines.mjs";

test("peer addresses: ssh hosts, plain folders and Windows drives; odd folder names are refused before reaching a remote shell", () => {
  assert.equal(parsePeer(" "), null);
  assert.deepEqual(parsePeer("box:E:/Projects/app/"), { url: "box:E:/Projects/app/", host: "box", dir: "E:/Projects/app" });
  assert.equal(parsePeer("C:/work/app").host, null);
  assert.equal(parsePeer("/work/app").host, null);
  for (const bad of ["box:/a b", "box:/a;rm", "box:$(id)", "box:E:\\app"]) assert.ok(parsePeer(bad).error, bad);
});

test("web addresses, public code hosts and origin itself are never taken as the other machine", () => twoMachines(({ origin, mac, win, sync, said }) => {
  for (const bad of ["https://github.com/a/b", "ssh://box/work/app", "git@github.com:a/b.git", "ssh.github.com:a/b.git", "git@gitlab.com:a/b"]) assert.ok(parsePeer(bad).error, bad);
  assert.equal(parsePeer("me@github.company.lan:/work/app").error, undefined);
  const before = git(["for-each-ref"], origin);
  for (const url of [origin, `${origin}/`]) {
    git(["config", "fuyu.peer", url], mac);
    commit(mac, "mac.txt", `${url}\n`);
    assert.equal(sync().state, "failed");
    assert.match(said.join("\n"), /和 origin 是同一个地址/);
  }
  assert.equal(git(["for-each-ref"], origin), before);
  git(["config", "fuyu.peer", win], mac);
  assert.equal(sync().state, "synced");
}));

test("the reason shown is the first line that explains something, and only an unreachable host counts as offline", () => {
  const git = "fatal: Could not read from remote repository.\n\nPlease make sure you have the correct access rights\nand the repository exists.\n";
  const reasons = [
    ["ssh: connect to host box port 22: Operation timed out", true],
    ["ssh: connect to host box port 22: Connection refused", true],
    ["ssh: Could not resolve hostname box: nodename nor servname provided, or not known", true],
    ["Connection closed by 198.18.0.1 port 22", true],
    ["Connection reset by 198.18.0.1 port 22", true],
    ["kex_exchange_identification: Connection closed by remote host", true],
    ["me@box: Permission denied (publickey).", false],
    ["Host key verification failed.", false],
  ];
  for (const [line, offline] of reasons) {
    const why = firstReason(`** WARNING: connection is not using a post-quantum key exchange algorithm.\r\n${line}\r\n${git}`);
    assert.equal(why, line);
    assert.equal(unreachable(why), offline, line);
  }
  assert.equal(firstReason("To box:/work/app\n ! [rejected] main -> main (non-fast-forward)\nerror: failed to push\n"), "! [rejected] main -> main (non-fast-forward)");
});

test("the answer survives a remote shell that garbles non-ASCII output and prints other lines", () => {
  const answer = { ok: false, blocked: [{ file: "文档.md", why: "暂存区里有它的改动" }] };
  const line = answerLine(answer);
  assert.match(line, /^[\x20-\x7e]+$/);
  assert.deepEqual(readAnswer(`profile banner\r\n${line}\r\n`), answer);
  assert.equal(readAnswer("[mq] unknown command"), null);
});

test("trouble that lasts is announced once after its grace period, and again only after a long while", () => {
  const dir = mkdtempSync(path.join(tmpdir(), "mq-peer-note-"));
  const hour = 60 * 60_000;
  const calls = [];
  const deps = (now) => ({ now, env: {}, notifyUser: () => {}, wakeWith: { byId: () => (calls.push(now), { ok: true, via: "test" }) } });
  const trouble = { key: "blocked", summary: "s", message: "m", graceMs: 2 * hour };
  try {
    for (const at of [0, 1, 2, 3, 7, 8]) noteTrouble(dir, trouble, deps(at * hour + 1));
    assert.deepEqual(calls, [2 * hour + 1, 8 * hour + 1]);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("trouble whose alert broke off halfway is announced again the next round, not counted as announced", () => {
  const dir = mkdtempSync(path.join(tmpdir(), "mq-peer-note-"));
  const trouble = { key: "undone", summary: "s", message: "m", remindMs: Infinity };
  const told = [];
  const deps = (byId) => ({ env: {}, notifyUser: (_title, summary) => told.push(summary), wakeWith: { byId } });
  try {
    assert.throws(() => noteTrouble(dir, trouble, deps(() => {
      throw new Error("broke off");
    })), /broke off/);
    assert.equal(noteTrouble(dir, trouble, deps(() => ({ ok: true, via: "test" }))), true);
    assert.deepEqual(told, ["s"]);
    assert.equal(noteTrouble(dir, trouble, deps(() => assert.fail("announced twice"))), false);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("conflicts in generated files come with the command that rebuilds them", () => {
  for (const file of ["pnpm-lock.yaml", "src/desktop/tauri/Cargo.lock", "src/desktop/ui/windows/settings/searchIndex.json"]) assert.ok(remakeCommand(file), file);
  assert.equal(remakeCommand("src/app.ts"), null);
});
