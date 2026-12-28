import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { biggestBuildDirs, compilesHere, freeSpaceAt, makeRoom } from "../../../scripts/heavy/disk.mjs";
import { run } from "../../../scripts/heavy/heavy.mjs";
import { classifyJob } from "../../../scripts/heavy/resources.mjs";

const GB = 1024 ** 3;

function inScratch(body) {
  const dir = mkdtempSync(path.join(os.tmpdir(), "heavy-disk-"));
  try {
    return body(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function attempt(before, after = before) {
  const lines = [];
  let cleaned = 0;
  const ok = makeRoom("target", {
    clean: () => { cleaned += 1; },
    log: (line) => lines.push(line),
    freeSpace: () => (cleaned ? after : before) * GB,
    biggest: () => [{ name: "app/agents", bytes: 28 * GB }, { name: "app/dev", bytes: GB }],
  });
  return { ok, cleaned, lines };
}

test("a build starts at once with enough space, after cleaning when space is low, and not at all when that isn't enough", () => {
  assert.deepEqual(attempt(50), { ok: true, cleaned: 0, lines: [] });
  assert.deepEqual(attempt(30), { ok: true, cleaned: 1, lines: [] });
  assert.deepEqual(attempt(3, 12), { ok: true, cleaned: 1, lines: [] });
  const full = attempt(3, 8.4);
  assert.deepEqual([full.ok, full.cleaned, full.lines.length], [false, 1, 1]);
  for (const part of ["8.4 GB", "app/agents（28.0 GB）、app/dev（1.0 GB）"]) assert.ok(full.lines[0].includes(part), full.lines[0]);
});

test("a folder that can't be measured doesn't hide that the disk is full", () => {
  const lines = [];
  const ok = makeRoom("target", { clean: () => {}, log: (line) => lines.push(line), freeSpace: () => GB, biggest: () => { throw new Error("gone"); } });
  assert.deepEqual([ok, lines.length], [false, 1]);
  assert.match(lines[0], /1\.0 GB/);
});

test("only what compiles on this computer is checked", () => {
  const checked = (command, env = {}) => compilesHere(command, classifyJob(command), env);
  for (const command of [["cargo", "build"], ["pnpm", "build:exe"], ["pnpm", "verify"], ["node", "scripts/next/dev.mjs", "--inside"]]) assert.equal(checked(command), true, command.join(" "));
  for (const command of [["node", "--test", "a.test.mjs"], ["eslint", "src"], ["node", "scripts/regression/run-regression.mjs"]]) assert.equal(checked(command), false, command.join(" "));
  assert.equal(checked(["cargo", "build"], { FUYU_CARGO_TARGET_ROOT: "C:/fuyu-runner/wt/1/src/desktop/tauri/target" }), false, "sent here by another computer");
});

test("a refused build is never launched and gives its place back, and a job sent to the remote is not checked", () => inScratch((dir) => {
  const env = { FUYU_HEAVY_DIR: dir, FUYU_HEAVY_SLOTS: "1", FUYU_HEAVY_MAX_LOAD: "off", FUYU_HEAVY: "", FUYU_HEAVY_REMOTE: "off" };
  let launched = 0;
  const options = { afterJob: () => {}, log: () => {}, spawn: () => { launched += 1; return { status: 0 }; } };
  const asked = [];
  const room = (answer) => (target) => { asked.push(target); return answer; };
  assert.equal(run(["--", "cargo", "build"], env, { ...options, room: room(false) }), 75);
  assert.deepEqual([launched, asked.length], [0, 1]);
  assert.equal(run(["--", "cargo", "build"], env, { ...options, room: room(true) }), 0);
  assert.deepEqual([launched, asked.length], [1, 2]);
  assert.equal(run(["--", "cargo", "build"], env, { ...options, room: room(false), hostOf: () => ({ host: "winrel-test" }), remote: () => 0 }), 0);
  assert.deepEqual([launched, asked.length], [1, 2]);
}));

test("old builds are cleaned while the job still holds its place, so the next one can't start on them", () => inScratch((dir) => {
  const env = { FUYU_HEAVY_DIR: dir, FUYU_HEAVY_SLOTS: "1", FUYU_HEAVY_MAX_LOAD: "off", FUYU_HEAVY: "", FUYU_HEAVY_REMOTE: "off" };
  const start = (afterJob) => run(["--", "cargo", "build"], env, { afterJob, log: () => {}, room: () => true, spawn: () => ({ status: 0 }) });
  const held = () => readdirSync(path.join(dir, "slots")).length;
  let during = 0;
  start(() => { during = held(); });
  assert.deepEqual([during, held()], [1, 0]);
  assert.throws(() => start(() => { throw new Error("cleaning failed"); }), /cleaning failed/);
  assert.equal(held(), 0, "the place is free again even when cleaning fails");
}));

test("space is read at the nearest folder that exists, and the biggest build folders come first", () => inScratch((dir) => {
  const missing = path.join(dir, "not", "there");
  assert.ok(Number.isFinite(freeSpaceAt(missing)) && freeSpaceAt(missing) > 0);
  for (const [name, size] of [["agents", 30], ["debug", 10], ["dev", 20]]) {
    mkdirSync(path.join(dir, name));
    writeFileSync(path.join(dir, name, "x"), "x".repeat(size));
  }
  const targets = [{ name: "app/target", target: dir }, { name: "gone", target: missing }];
  assert.deepEqual(biggestBuildDirs(targets, 2), [{ name: "app/target/agents", bytes: 30 }, { name: "app/target/dev", bytes: 20 }]);
}));
