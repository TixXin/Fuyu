import assert from "node:assert/strict";
import test from "node:test";
import { settleRollback } from "../../../src/desktop/ui/lib/settings-backup/unfinishedRollback.ts";
import { restoreUpdateBackup } from "../../../src/desktop/ui/lib/settings-backup/updateBackupRestore.ts";
import { KEYS_TIED_TO_SETTINGS } from "../../../src/desktop/ui/lib/settings-backup/wholePage.ts";

const HOLD = "fuyu-rollback-started";
const ID = "pre-update-0.4.0-20261201-100000";
const CURRENT = { "fuyu-locale": "\"zh-CN\"", "fuyu-todo-prefs": "current" };
const OLD = { "fuyu-settings-file-synced": "2:old", "fuyu-locale": "\"en\"" };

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

test("no window saves the old settings between putting the backup in place and the restart", async () => {
  const storage = storageOf(CURRENT);
  const holdWhileWriting = [];
  const { setItem } = storage;
  storage.setItem = (key, value) => {
    setItem(key, value);
    holdWhileWriting.push(storage.getItem(HOLD));
  };
  let atRestart = null;
  let handedOver = null;
  await restoreUpdateBackup(ID, storage, {
    prepare: async (id, page) => { handedOver = { id, page }; return { ...OLD }; },
    cancel: async () => assert.fail("nothing to cancel"),
    restart: async () => { atRestart = storage.all(); },
  });
  assert.deepEqual(atRestart, { ...OLD, [HOLD]: ID });
  assert.deepEqual(handedOver, { id: ID, page: CURRENT });
  assert.ok(holdWhileWriting.every((held) => held === ID));
});

test("a restore that cannot restart puts everything back and is called off", async () => {
  const storage = storageOf(CURRENT);
  let cancelled = 0;
  await assert.rejects(restoreUpdateBackup(ID, storage, {
    prepare: async () => ({ ...OLD }),
    cancel: async () => { cancelled += 1; },
    restart: async () => { throw new Error("no restart"); },
  }), /no restart/);
  assert.equal(cancelled, 1);
  assert.deepEqual(storage.all(), CURRENT);
});

test("a damaged backup changes nothing", async () => {
  const storage = storageOf(CURRENT);
  await assert.rejects(restoreUpdateBackup(ID, storage, {
    prepare: async () => { throw new Error("damaged"); },
    cancel: async () => assert.fail("nothing to cancel"),
    restart: async () => assert.fail("no restart"),
  }), /damaged/);
  assert.deepEqual(storage.all(), CURRENT);
});

test("the start after a restore does not bring back what an earlier unfinished rollback kept", async () => {
  const storage = storageOf({ ...OLD, [HOLD]: ID });
  const readState = async () => ({ pending: false, unfinished: { toVersion: "0.4.0", localStorage: { "fuyu-locale": "\"ja\"" } } });
  await settleRollback(storage, { readState, sayNotPutBack: async () => assert.fail("nothing to tell"), letOthersFinish: async () => {} });
  assert.deepEqual(storage.all(), OLD);
});

test("a backup of only the settings leaves daily widgets, quick launch and migration marks alone", async () => {
  const page = { "fuyu-daily-widgets": "{\"water\":3}", "fuyu-quick-launch": "{}", "fuyu-glass-backdrop-default-v1": "1" };
  const tiedToSettings = Object.fromEntries(KEYS_TIED_TO_SETTINGS.map((key) => [key, "now"]));
  const storage = storageOf({ ...CURRENT, ...page, ...tiedToSettings });
  let atRestart = null;
  await restoreUpdateBackup(ID, storage, {
    prepare: async () => ({ "fuyu-locale": "\"en\"" }),
    cancel: async () => assert.fail("nothing to cancel"),
    restart: async () => { atRestart = storage.all(); },
  });
  assert.deepEqual(atRestart, { ...page, "fuyu-locale": "\"en\"", [HOLD]: ID });
});

test("a settings-only backup that includes daily widgets restores it", async () => {
  const storage = storageOf({ ...CURRENT, "fuyu-daily-widgets": "{\"version\":1,\"water\":{\"2026-12-26\":5}}" });
  let atRestart = null;
  await restoreUpdateBackup(ID, storage, {
    prepare: async () => ({ "fuyu-locale": "\"en\"", "fuyu-daily-widgets": "{\"version\":1,\"water\":{\"2026-12-25\":2}}" }),
    cancel: async () => assert.fail("nothing to cancel"),
    restart: async () => { atRestart = storage.all(); },
  });
  assert.deepEqual(atRestart, { "fuyu-locale": "\"en\"", "fuyu-daily-widgets": "{\"version\":1,\"water\":{\"2026-12-25\":2}}", [HOLD]: ID });
});

test("a backup without any setting, made while settings.json was damaged, leaves the settings alone too", async () => {
  const page = { ...CURRENT, "fuyu-daily-widgets": "{\"water\":3}", "fuyu-settings-file-synced": "2:now" };
  const storage = storageOf(page);
  let atRestart = null;
  await restoreUpdateBackup(ID, storage, {
    prepare: async () => ({}),
    cancel: async () => assert.fail("nothing to cancel"),
    restart: async () => { atRestart = storage.all(); },
  });
  assert.deepEqual(atRestart, { ...page, [HOLD]: ID });
});

test("a whole page with every setting at its default still puts the defaults back", async () => {
  const storage = storageOf(CURRENT);
  let atRestart = null;
  await restoreUpdateBackup(ID, storage, {
    prepare: async () => ({ "fuyu-settings-file-synced": "2:old" }),
    cancel: async () => assert.fail("nothing to cancel"),
    restart: async () => { atRestart = storage.all(); },
  });
  assert.deepEqual(atRestart, { "fuyu-settings-file-synced": "2:old", [HOLD]: ID });
});

test("what was last merged into the settings never outlives the settings it belongs to", async () => {
  const { ACTIONS_LOCAL_KEY } = await import("../../../src/desktop/ui/features/actions/storage.ts");
  const { ROSTER_LOCAL_KEY } = await import("../../../src/desktop/ui/lib/plugin-roster/roster.ts");
  const { STORAGE_MIRROR_LOCAL_KEY } = await import("../../../src/desktop/ui/lib/plugin-storage/mirror.ts");
  for (const key of [ACTIONS_LOCAL_KEY, ROSTER_LOCAL_KEY, STORAGE_MIRROR_LOCAL_KEY]) assert.ok(KEYS_TIED_TO_SETTINGS.includes(key), key);
});

test("a restore whose files were never replaced puts the page back at the next start", async () => {
  const storage = storageOf(CURRENT);
  let kept = null;
  await restoreUpdateBackup(ID, storage, {
    prepare: async (_, page) => { kept = page; return { ...OLD }; },
    cancel: async () => assert.fail("nothing to cancel"),
    restart: async () => {},
  });
  const readState = async () => ({ pending: false, unfinished: { toVersion: ID, localStorage: kept, outdated: false } });
  assert.equal(await settleRollback(storage, { readState, sayNotPutBack: async () => assert.fail("nothing to tell"), letOthersFinish: async () => {} }), true);
  assert.deepEqual(storage.all(), CURRENT);
});
