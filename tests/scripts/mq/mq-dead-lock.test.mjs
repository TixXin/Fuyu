import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { existsSync, readFileSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { DEAD_LOCK_MS, gitsListed, runningGits, sinceElapsed } from "../../../scripts/mq/deadLock.mjs";
import { finishLeftover } from "../../../scripts/mq/sync.mjs";
import { markTakenBack, takeJournal } from "../../../scripts/mq/syncJournal.mjs";
import { killBeforeMainMoves, refLocks, runPeer } from "./killedRound.mjs";
import { commit, git, head, lines, status, text, twoMachines } from "./twoMachines.mjs";

const MINUTE = 60_000;
const quiet = { running: () => [] };
const journalOf = (dir) => path.join(dir, ".git", "fuyu-sync-journal.json");
const readJournal = (dir) => JSON.parse(readFileSync(journalOf(dir), "utf8"));
const touch = (file, at) => utimesSync(file, new Date(at), new Date(at));
const tryStop = (dir) => spawnSync("git", ["fsmonitor--daemon", "stop"], { cwd: dir });
const gonePid = () => spawnSync(process.execPath, ["-e", ""]).pid;

function age(dir, ms) {
  const at = Date.now() - ms;
  writeFileSync(journalOf(dir), JSON.stringify({ ...readJournal(dir), since: at - 1000 }));
  for (const file of refLocks(dir)) if (existsSync(file)) touch(file, at);
}

test("locks left by a sync killed together with its git are kept while fresh, then cleared, and the sync goes on", () => twoMachines(async ({ mac, win, dispatch, sync }) => {
  sync();
  commit(win, "f.txt", lines({ 1: "incoming" }));
  await killBeforeMainMoves(mac, runPeer(mac, dispatch), { gitDies: true });
  const [, main] = refLocks(mac);
  assert.ok(existsSync(main), "the kill left main.lock behind");
  const early = finishLeftover(mac, quiet);
  assert.equal(early.ok, false);
  assert.match(early.failed, /main\.lock[\s\S]*5 分钟/);
  assert.ok(existsSync(main));
  assert.equal(status(mac), "", "the half written round is already undone");
  age(mac, DEAD_LOCK_MS + MINUTE);
  assert.equal(finishLeftover(mac, quiet).ok, true);
  assert.deepEqual(refLocks(mac).filter(existsSync), []);
  assert.equal(sync().state, "synced");
  assert.equal(head(mac), head(win));
  assert.equal(text(mac, "f.txt"), lines({ 1: "incoming" }));
  commit(mac, "own.txt", "own\n");
}));

function leftBehind(dir, { lockAt = Date.now() - 10 * MINUTE, content, headLock = "", headAt = lockAt, pid = gonePid(), target = git(["commit-tree", "-p", "HEAD", "-m", "incoming", "HEAD^{tree}"], dir) } = {}) {
  const [headFile, mainFile] = refLocks(dir);
  writeFileSync(mainFile, content ?? `${target}\n`);
  touch(mainFile, lockAt);
  if (headLock !== null) {
    writeFileSync(headFile, headLock);
    touch(headFile, headAt);
  }
  writeFileSync(journalOf(dir), JSON.stringify({ head: head(dir), merged: target, label: "test", edits: [], parked: false, pid, since: Date.now() - 90 * MINUTE }));
  return mainFile;
}

const started = (at) => ({ running: () => [{ pid: 4242, started: at }] });
const long = 24 * 60 * MINUTE;

for (const [what, left, deps] of [
  ["with HEAD.lock", {}, quiet],
  ["without HEAD.lock", { headLock: null }, quiet],
  ["while a git that started after it runs", {}, started(Date.now())],
]) {
  test(`a dead sync's old main.lock is cleared ${what}`, () => twoMachines(({ mac }) => {
    leftBehind(mac, left);
    assert.equal(finishLeftover(mac, deps).ok, true);
    assert.deepEqual([...refLocks(mac), journalOf(mac)].filter(existsSync), []);
  }));
}

for (const [what, left, deps, why, byHand] of [
  ["the process that wrote the record is alive", { pid: process.ppid }, quiet, /还在/, true],
  ["it is fresh", { lockAt: Date.now() }, quiet, /分钟/],
  ["a git that started before it still runs", {}, started(Date.now() - long), /4242/, true],
  ["a git whose start time is unknown runs", {}, started(NaN), /4242/, true],
  ["the running programs cannot be listed", {}, { running: () => { throw new Error("no list"); } }, /查不到/, true],
]) {
  test(`main.lock stays, and so does the record, when ${what}`, () => twoMachines(({ mac }) => {
    const lock = leftBehind(mac, left);
    const result = finishLeftover(mac, deps);
    assert.equal(result.ok, false);
    assert.match(result.failed, /main\.lock/);
    assert.match(result.failed, why);
    if (byHand) assert.match(result.failed, /手动[\s\S]*main\.lock[\s\S]*HEAD\.lock[\s\S]*一起删掉/);
    else assert.doesNotMatch(result.failed, /手动/);
    assert.ok(existsSync(lock));
    assert.ok(existsSync(journalOf(mac)), "a later round can still tell whose lock it is");
  }));
}

for (const [what, left] of [
  ["it holds another commit", { content: `${"1".repeat(40)}\n` }],
  ["it is empty", { content: "" }],
  ["it is older than the killed round", { lockAt: Date.now() - long, headLock: null }],
  ["HEAD.lock is older than the killed round", { headAt: Date.now() - long }],
  ["HEAD.lock is not the one that round made", { headLock: "ref: refs/heads/other\n" }],
]) {
  test(`main.lock stays when ${what}`, () => twoMachines(({ mac }) => {
    const lock = leftBehind(mac, left);
    finishLeftover(mac, quiet);
    assert.ok(existsSync(lock));
  }));
}

test("a file deleted after the half written round was undone is not put back again while the lock waits", () => twoMachines(({ mac }) => {
  const target = commit(mac, "f.txt", lines({ 1: "incoming" }));
  git(["reset", "-q", "--hard", "HEAD~1"], mac);
  leftBehind(mac, { target });
  const { pid, since } = readJournal(mac);
  const waiting = started(Date.now() - long);
  rmSync(path.join(mac, "f.txt"));
  assert.equal(finishLeftover(mac, waiting).ok, false);
  assert.equal(text(mac, "f.txt"), lines(), "what the round may have left half done is undone once");
  rmSync(path.join(mac, "f.txt"));
  assert.equal(finishLeftover(mac, waiting).ok, false);
  assert.equal(status(mac), "D f.txt");
  assert.deepEqual([readJournal(mac).pid, readJournal(mac).since], [pid, since], "the record still names the dead process and its time");
  assert.equal(finishLeftover(mac, quiet).ok, true);
  assert.equal(status(mac), "D f.txt");
}));

test("a record that changed meanwhile is not overwritten by the note that files were put back", () => twoMachines(({ mac }) => {
  leftBehind(mac);
  const record = readJournal(mac);
  markTakenBack(mac, { ...record, since: record.since - 1 });
  assert.deepEqual(readJournal(mac), record);
  rmSync(journalOf(mac));
  markTakenBack(mac, record);
  assert.equal(existsSync(journalOf(mac)), false);
}));

test("a newer round's record is not taken in place of the dead one", () => twoMachines(({ mac }) => {
  leftBehind(mac);
  const record = readJournal(mac);
  assert.equal(takeJournal(mac, { ...record, since: record.since - 1 }), false);
  assert.deepEqual(readJournal(mac), record);
  assert.equal(takeJournal(mac, record), true);
  assert.equal(takeJournal(mac, record), false);
}));

test("a running git is listed with the time it started", async () => {
  const before = Date.now();
  const child = spawn("git", ["cat-file", "--batch"], { stdio: ["pipe", "ignore", "ignore"] });
  await once(child, "spawn");
  try {
    const found = runningGits().find(({ pid }) => pid === child.pid);
    assert.ok(found, "the git just started is in the list");
    assert.ok(found.started >= before - 2000 && found.started <= Date.now() + 2000, `started at ${found.started}, asked between ${before} and now`);
  } finally {
    child.stdin.end();
    await once(child, "exit");
  }
});

test("a resident file watcher is left out of the list", { skip: process.platform === "linux" }, () => twoMachines(async ({ mac }) => {
  const child = spawn("git", ["fsmonitor--daemon", "run", "--ipc-threads=2"], { cwd: mac, stdio: "ignore" });
  const gone = once(child, "exit");
  await once(child, "spawn");
  try {
    const listed = runningGits();
    assert.equal(child.exitCode, null, "the watcher ran the whole time");
    assert.ok(!listed.some(({ pid }) => pid === child.pid));
  } finally {
    tryStop(mac);
    child.kill();
    await gone;
  }
}));

test("only a git whose whole command is the file watcher is left out", () => {
  const names = ["  1 01:00:00 git", "  2 01:00:00 /usr/bin/git", "  3 01:00:00 /Applications/My Tools/bin/git", "  4 01:00:00 git", "  5 01:00:00 git", "  6 01:00:00 git", "  7 01:00:00 /bin/zsh", "  8 01:00:00 git"].join("\n");
  const commands = [
    "  1 git fsmonitor--daemon run",
    "  2 /usr/bin/git fsmonitor--daemon run --detach --ipc-threads=8",
    "  3 /Applications/My Tools/bin/git fsmonitor--daemon run --detach",
    "  4 git commit -m fsmonitor--daemon run",
    "  5 git commit -m tools/git fsmonitor--daemon run",
    "  6 git merge --ff-only main",
    "  7 /bin/zsh -c git fsmonitor--daemon run",
  ].join("\n");
  assert.deepEqual(gitsListed(names, commands, 3_600_000), [4, 5, 6, 8].map((pid) => ({ pid, started: 0 })));
});

test("elapsed times from ps are read with hours and days", () => {
  assert.deepEqual(["00:05", "02:03", "01:00:00", "2-01:00:00"].map((elapsed) => -sinceElapsed(elapsed, 0) / 1000), [5, 123, 3600, 176_400]);
});
