import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { existsSync, readFileSync, utimesSync, writeFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { DEAD_LOCK_MS, runningGits, sinceElapsed } from "../../../scripts/mq/deadLock.mjs";
import { finishLeftover } from "../../../scripts/mq/sync.mjs";
import { takeJournal } from "../../../scripts/mq/syncJournal.mjs";
import { killBeforeMainMoves, refLocks, runPeer } from "./killedRound.mjs";
import { commit, git, head, lines, status, text, twoMachines } from "./twoMachines.mjs";

const MINUTE = 60_000;
const quiet = { running: () => [] };
const journalOf = (dir) => path.join(dir, ".git", "fuyu-sync-journal.json");
const readJournal = (dir) => JSON.parse(readFileSync(journalOf(dir), "utf8"));
const touch = (file, at) => utimesSync(file, new Date(at), new Date(at));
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

function leftBehind(dir, { lockAt = Date.now() - 10 * MINUTE, content, headLock = "", headAt = lockAt, pid = gonePid() } = {}) {
  const target = git(["commit-tree", "-p", "HEAD", "-m", "incoming", "HEAD^{tree}"], dir);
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

for (const [what, left, deps, why] of [
  ["the process that wrote the record is alive", { pid: process.ppid }, quiet, /还在/],
  ["it is fresh", { lockAt: Date.now() }, quiet, /分钟/],
  ["a git that started before it still runs", {}, started(Date.now() - long), /4242/],
  ["a git whose start time is unknown runs", {}, started(NaN), /4242/],
  ["the running programs cannot be listed", {}, { running: () => { throw new Error("no list"); } }, /查不到/],
]) {
  test(`main.lock stays, and so does the record, when ${what}`, () => twoMachines(({ mac }) => {
    const lock = leftBehind(mac, left);
    const result = finishLeftover(mac, deps);
    assert.equal(result.ok, false);
    assert.match(result.failed, /main\.lock/);
    assert.match(result.failed, why);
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

test("elapsed times from ps are read with hours and days", () => {
  assert.deepEqual(["00:05", "02:03", "01:00:00", "2-01:00:00"].map((elapsed) => -sinceElapsed(elapsed, 0) / 1000), [5, 123, 3600, 176_400]);
});
