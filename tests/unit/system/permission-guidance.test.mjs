import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { en, zhCN } from "../../../src/desktop/ui/i18n/sections/settings/permissions.ts";
import { permissionRowPhase } from "../../../src/desktop/ui/lib/system-permissions/rowState.ts";
import {
  clearPermissionRecheck,
  loadPermissionRechecks,
  markPermissionRecheck,
  normalizePermissionRechecks,
  PERMISSION_RECHECK_KEY,
} from "../../../src/desktop/ui/lib/system-permissions/storage.ts";

class MemoryStorage {
  map = new Map();
  getItem(key) { return this.map.has(key) ? this.map.get(key) : null; }
  setItem(key, value) { this.map.set(key, String(value)); }
  removeItem(key) { this.map.delete(key); }
  clear() { this.map.clear(); }
}

const storage = new MemoryStorage();
globalThis.window = { localStorage: storage };

beforeEach(() => {
  storage.clear();
});

test("permissionRowPhase handles accessibility missing, stale after asking, and granted", () => {
  const empty = new Set();
  assert.equal(permissionRowPhase({ kind: "accessibility", granted: false }, empty, empty), "missing");
  assert.equal(permissionRowPhase({ kind: "accessibility", granted: false }, new Set(["accessibility"]), empty), "stale");
  assert.equal(permissionRowPhase({ kind: "accessibility", granted: true }, new Set(["accessibility"]), empty), "granted");
});

test("permissionRowPhase handles screen recording restart flow and stale after restart", () => {
  const empty = new Set();
  assert.equal(permissionRowPhase({ kind: "screenRecording", granted: false }, empty, empty), "missing");
  assert.equal(permissionRowPhase({ kind: "screenRecording", granted: false }, new Set(["screenRecording"]), empty), "restartNeeded");
  assert.equal(permissionRowPhase({ kind: "screenRecording", granted: false }, empty, new Set(["screenRecording"])), "stale");
  assert.equal(
    permissionRowPhase({ kind: "screenRecording", granted: false }, new Set(["screenRecording"]), new Set(["screenRecording"])),
    "restartNeeded",
  );
  assert.equal(permissionRowPhase({ kind: "screenRecording", granted: true }, empty, new Set(["screenRecording"])), "granted");
});

test("permission recheck storage normalizes, marks, clears, and removes key when empty", () => {
  assert.deepEqual(normalizePermissionRechecks(null), []);
  assert.deepEqual(normalizePermissionRechecks(["screenRecording", "unknown", "screenRecording", 123]), ["screenRecording"]);

  storage.setItem(PERMISSION_RECHECK_KEY, "{broken");
  assert.deepEqual([...loadPermissionRechecks()], []);

  const afterMark = markPermissionRecheck("screenRecording");
  assert.deepEqual([...afterMark], ["screenRecording"]);
  assert.deepEqual([...loadPermissionRechecks()], ["screenRecording"]);

  const afterClear = clearPermissionRecheck("screenRecording");
  assert.deepEqual([...afterClear], []);
  assert.equal(storage.getItem(PERMISSION_RECHECK_KEY), null);
});

test("zh-CN and en permission copy explain removing old entries and manual reset", () => {
  assert.match(zhCN.staleAccessibility, /−/);
  assert.match(zhCN.staleAccessibility, /重新添加/);
  assert.match(zhCN.staleScreenRecording, /−/);
  assert.match(zhCN.staleScreenRecording, /重开/);
  assert.match(zhCN.hint, /tccutil reset/);

  assert.match(en.staleAccessibility, /−|-/);
  assert.match(en.staleAccessibility, /add it again/i);
  assert.match(en.staleScreenRecording, /−|-/);
  assert.match(en.staleScreenRecording, /restart/i);
  assert.match(en.hint, /tccutil reset/);
});
