import assert from "node:assert/strict";
import test from "node:test";
import { createStorageSync } from "../../../src/desktop/ui/features/updater/pluginStorageSync.ts";
import { MAX_PLUGIN_STORAGE_BYTES, parseStorageMirror, reconcileStorage, storagePrint } from "../../../src/desktop/ui/lib/plugin-storage/mirror.ts";
import { BACKUP_KEYS } from "../../../src/desktop/ui/lib/settings-backup/backup.ts";

const notes = (values) => ({ id: "@ann/notes", values });
const seenOf = (...items) => ({ seen: Object.fromEntries(items.map((item) => [item.id, storagePrint(item.values)])) });
const NONE = { seen: {} };

test("plugin storage travels with the settings backup, its local bookkeeping does not", () => {
  assert.ok(BACKUP_KEYS.includes("fuyu-plugin-storage"));
  assert.ok(!BACKUP_KEYS.includes("fuyu-plugin-storage-local"));
});

test("the mirror keeps only well-formed items under the size limit", () => {
  const big = { blob: "a".repeat(MAX_PLUGIN_STORAGE_BYTES) };
  const text = JSON.stringify([notes({ a: 1 }), notes({ b: 2 }), { id: "../x", values: { a: 1 } }, { id: "@ann/big", values: big }, { id: "@ann/empty", values: {} }, { id: "timer", values: { n: 1 } }]);
  assert.deepEqual(parseStorageMirror(text), [notes({ a: 1 }), { id: "timer", values: { n: 1 } }]);
  assert.deepEqual(parseStorageMirror("{oops"), []);
});

test("what a plugin writes goes into the mirror", () => {
  const plan = reconcileStorage([notes({ theme: "dark" })], [], NONE);
  assert.deepEqual(plan.mirror, [notes({ theme: "dark" })]);
  assert.deepEqual(plan.replace, []);
  assert.ok(plan.mirrorChanged && plan.seenChanged);
});

test("what sync brings replaces the plugin's storage when the plugin has not changed it since", () => {
  const old = notes({ theme: "dark" });
  const incoming = notes({ theme: "light" });
  const plan = reconcileStorage([old], [incoming], seenOf(old));
  assert.deepEqual(plan.replace, [incoming]);
  assert.deepEqual(plan.mirror, [incoming]);
  assert.equal(plan.seen["@ann/notes"], storagePrint(incoming.values));
});

test("a plugin installed on a new device gets the storage the others synced", () => {
  const incoming = notes({ theme: "light" });
  assert.deepEqual(reconcileStorage([], [incoming], NONE).replace, [incoming]);
});

test("when both sides changed, this device's own write wins and goes out", () => {
  const plan = reconcileStorage([notes({ theme: "blue" })], [notes({ theme: "light" })], seenOf(notes({ theme: "dark" })));
  assert.deepEqual(plan.replace, []);
  assert.deepEqual(plan.mirror, [notes({ theme: "blue" })]);
});

test("storage another device dropped stays here, and data removed here leaves the mirror", () => {
  const kept = notes({ theme: "dark" });
  const dropped = reconcileStorage([kept], [], seenOf(kept));
  assert.deepEqual(dropped.replace, []);
  assert.deepEqual(dropped.mirror, []);
  assert.equal(dropped.mirrorChanged, false);

  const removed = reconcileStorage([], [kept], seenOf(kept));
  assert.deepEqual(removed.replace, []);
  assert.deepEqual(removed.mirror, []);
  assert.deepEqual(removed.seen, {});
});

test("the runner writes sync's values into the host and retries one the host refused", async () => {
  const incoming = notes({ theme: "light" });
  let mirror = [incoming];
  let local = seenOf(notes({ theme: "dark" }));
  const replaced = [];
  let refuse = true;
  const deps = {
    list: async () => [notes({ theme: "dark" })],
    replace: async (item) => {
      replaced.push(item);
      if (refuse) throw new Error("too-large");
    },
    loadMirror: () => mirror,
    saveMirror: (items) => {
      mirror = [...items];
    },
    loadLocal: () => local,
    saveLocal: (next) => {
      local = next;
    },
  };
  await createStorageSync(deps).run();
  assert.equal(local.seen["@ann/notes"], storagePrint({ theme: "dark" }));
  refuse = false;
  await createStorageSync(deps).run();
  assert.deepEqual(replaced, [incoming, incoming]);
  assert.equal(local.seen["@ann/notes"], storagePrint({ theme: "light" }));
});
