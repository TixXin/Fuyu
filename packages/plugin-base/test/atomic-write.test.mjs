import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { AccessRecord } from "../src/host/access.mjs";
import { pruneStaleTempsSync, writeFileAtomicSync } from "../src/host/atomic-write.mjs";

const cleanup = [];
after(() => {
  for (const dir of cleanup) rmSync(dir, { recursive: true, force: true });
});

function makeDir(prefix) {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  cleanup.push(dir);
  return dir;
}

test("pruneStaleTempsSync removes only matching temp files older than one hour and leaves others untouched", () => {
  const dir = makeDir("fuyu-atomic-");
  const target = join(dir, "plugin-versions.json");
  const nowMs = Date.UTC(2026, 11, 13, 12, 0, 0);
  const oldSec = Math.floor((nowMs - 2 * 60 * 60 * 1000) / 1000);
  const freshSec = Math.floor((nowMs - 20 * 60 * 1000) / 1000);

  const staleSeq = join(dir, "plugin-versions.json.4321.7.tmp");
  const stalePid = join(dir, "plugin-versions.json.4321.tmp");
  const fresh = join(dir, "plugin-versions.json.4321.8.tmp");
  const unrelated = join(dir, "other.json.4321.1.tmp");
  const custom = join(dir, "plugin-versions.json.bak.tmp");
  const staleDir = join(dir, "plugin-versions.json.4321.9.tmp");

  writeFileSync(target, "{}");
  for (const file of [target, staleSeq, stalePid, unrelated, custom]) {
    if (file !== target) writeFileSync(file, "partial");
    utimesSync(file, oldSec, oldSec);
  }
  writeFileSync(fresh, "partial");
  utimesSync(fresh, freshSec, freshSec);
  mkdirSync(staleDir);
  utimesSync(staleDir, oldSec, oldSec);

  const removed = pruneStaleTempsSync(target, { now: () => nowMs });
  assert.equal(removed, 2);
  assert.equal(existsSync(staleSeq), false);
  assert.equal(existsSync(stalePid), false);
  assert.equal(existsSync(target), true);
  assert.equal(existsSync(fresh), true);
  assert.equal(existsSync(unrelated), true);
  assert.equal(existsSync(custom), true);
  assert.equal(existsSync(staleDir), true);
});

test("writeFileAtomicSync replaces target cleanly and AccessRecord.load prunes stale access.json temps", () => {
  const dir = makeDir("fuyu-access-prune-");
  const store = join(dir, "access.json");
  const nowMs = Date.UTC(2026, 11, 13, 12, 0, 0);
  const oldSec = Math.floor((nowMs - 90 * 60 * 1000) / 1000);

  const stale = join(dir, "access.json.8888.tmp");
  const keep = join(dir, "access.json.keep.tmp");
  writeFileSync(stale, "leftover");
  writeFileSync(keep, "foreign");
  utimesSync(stale, oldSec, oldSec);
  utimesSync(keep, oldSec, oldSec);

  const record = new AccessRecord({ file: store, now: () => nowMs }).load();
  assert.equal(existsSync(stale), false);
  assert.equal(existsSync(keep), true);

  writeFileAtomicSync(store, '{"ok":true}\n');
  assert.equal(readFileSync(store, "utf8"), '{"ok":true}\n');
  assert.ok(record);
});
