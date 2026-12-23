import assert from "node:assert/strict";
import test from "node:test";
import { settleFailedRollback, settleRollback } from "../../../src/desktop/ui/lib/settings-backup/unfinishedRollback.ts";

const HOLD = "fuyu-rollback-started";

function storageOf(initial) {
  const store = new Map(Object.entries(initial));
  return {
    get length() { return store.size; },
    key: (index) => [...store.keys()][index] ?? null,
    getItem: (key) => store.get(key) ?? null,
    setItem: (key, value) => { store.set(key, value); },
    removeItem: (key) => { store.delete(key); },
    all: () => Object.fromEntries(store),
  };
}

const old = { [HOLD]: "0.4.0", "fuyu-update-channel": "stable", "fuyu-daily-widgets": "old" };

test("a start without a rollback asks nothing", async () => {
  const storage = storageOf({ "fuyu-locale": "\"en\"" });
  await settleRollback(storage, async () => assert.fail("not asked"));
  assert.deepEqual(storage.all(), { "fuyu-locale": "\"en\"" });
});

test("a rollback that never happened puts this version's own data back", async () => {
  const storage = storageOf({ ...old, "fuyu-old-only": "1" });
  const kept = { "fuyu-update-channel": "beta", "fuyu-daily-widgets": "current" };
  await settleRollback(storage, async () => ({ pending: false, unfinished: { toVersion: "0.4.0", localStorage: kept } }));
  assert.deepEqual(storage.all(), kept);
});

test("a window opened while the installer is still running leaves everything as it is", async () => {
  const storage = storageOf(old);
  await settleRollback(storage, async () => ({ pending: true, unfinished: null }));
  assert.deepEqual(storage.all(), old);
});

test("after a rollback that worked, or without a kept backup, only the hold goes away", async () => {
  const { [HOLD]: _, ...rest } = old;
  for (const unfinished of [null, { toVersion: "0.4.0", localStorage: null }]) {
    const storage = storageOf(old);
    await settleRollback(storage, async () => ({ pending: false, unfinished }));
    assert.deepEqual(storage.all(), rest);
  }
});

test("another window that finished first is not overwritten", async () => {
  const storage = storageOf(old);
  await settleRollback(storage, async () => {
    storage.removeItem(HOLD);
    storage.setItem("fuyu-daily-widgets", "changed since");
    return { pending: false, unfinished: { toVersion: "0.4.0", localStorage: { "fuyu-daily-widgets": "current" } } };
  });
  assert.equal(storage.getItem("fuyu-daily-widgets"), "changed since");
});

test("settings are not held forever when the app cannot answer", async (t) => {
  t.mock.method(console, "error", () => {});
  const storage = storageOf(old);
  await settleRollback(storage, async () => { throw new Error("no such command"); });
  assert.equal(storage.getItem(HOLD), null);
});

const failed = { pending: false, unfinished: { toVersion: "0.4.0", localStorage: { "fuyu-daily-widgets": "current" } } };

test("a window left open after the install failed puts this version's own data back and shows it", async () => {
  const storage = storageOf(old);
  let reloads = 0;
  await settleFailedRollback(storage, async () => failed, async () => {}, () => { reloads += 1; });
  assert.deepEqual(storage.all(), { "fuyu-daily-widgets": "current" });
  assert.equal(reloads, 1);
});

test("a failed install is left to the page that asked for it while that page is open", async () => {
  const storage = storageOf(old);
  const putBackByThePage = async () => {
    storage.removeItem(HOLD);
    storage.setItem("fuyu-daily-widgets", "put back by the page");
  };
  await settleFailedRollback(storage, async () => assert.fail("not asked"), putBackByThePage, () => assert.fail("not reloaded"));
  assert.equal(storage.getItem("fuyu-daily-widgets"), "put back by the page");
});

test("only one of the open windows puts the data back", async () => {
  const storage = storageOf(old);
  let reloads = 0;
  const inWindow = () => settleFailedRollback(storage, async () => failed, async () => {}, () => { reloads += 1; });
  await Promise.all([inWindow(), inWindow()]);
  assert.equal(reloads, 1);
});
