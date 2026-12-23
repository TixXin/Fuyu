import assert from "node:assert/strict";
import test from "node:test";
import { settleFailedRollback, settleRollback, waitBeforeSettling } from "../../../src/desktop/ui/lib/settings-backup/unfinishedRollback.ts";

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

const asking = (readState, sayNotPutBack = async () => assert.fail("nothing to tell"), letOthersFinish = async () => {}) => ({ readState, sayNotPutBack, letOthersFinish });

const old = { [HOLD]: "0.4.0", "fuyu-update-channel": "stable", "fuyu-daily-widgets": "old" };

test("a start without a rollback asks nothing", async () => {
  const storage = storageOf({ "fuyu-locale": "\"en\"" });
  await settleRollback(storage, asking(async () => assert.fail("not asked")));
  assert.deepEqual(storage.all(), { "fuyu-locale": "\"en\"" });
});

test("a rollback that never happened puts this version's own data back", async () => {
  const storage = storageOf({ ...old, "fuyu-old-only": "1" });
  const kept = { "fuyu-update-channel": "beta", "fuyu-daily-widgets": "current" };
  await settleRollback(storage, asking(async () => ({ pending: false, unfinished: { toVersion: "0.4.0", localStorage: kept } })));
  assert.deepEqual(storage.all(), kept);
});

test("a window opened while the installer is still running leaves everything as it is", async () => {
  const storage = storageOf(old);
  await settleRollback(storage, asking(async () => ({ pending: true, unfinished: null })));
  assert.deepEqual(storage.all(), old);
});

test("after a rollback that worked only the hold goes away, and a kept page that cannot be read is told", async () => {
  const { [HOLD]: _, ...rest } = old;
  for (const [unfinished, expected] of [[null, 0], [{ toVersion: "0.4.0", localStorage: null }, 1]]) {
    const storage = storageOf(old);
    let told = 0;
    await settleRollback(storage, asking(async () => ({ pending: false, unfinished }), async () => { told += 1; }));
    assert.deepEqual(storage.all(), rest);
    assert.equal(told, expected);
  }
});

test("another window that finished first is not overwritten", async () => {
  const storage = storageOf(old);
  await settleRollback(storage, asking(async () => {
    storage.removeItem(HOLD);
    storage.setItem("fuyu-daily-widgets", "changed since");
    return { pending: false, unfinished: { toVersion: "0.4.0", localStorage: { "fuyu-daily-widgets": "current" } } };
  }));
  assert.equal(storage.getItem("fuyu-daily-widgets"), "changed since");
});

test("settings are not held forever when the app cannot answer", async (t) => {
  t.mock.method(console, "error", () => {});
  const storage = storageOf(old);
  await settleRollback(storage, asking(async () => { throw new Error("no such command"); }));
  assert.equal(storage.getItem(HOLD), null);
});

const failed = { pending: false, unfinished: { toVersion: "0.4.0", localStorage: { "fuyu-daily-widgets": "current" } } };

test("a window left open after the install failed puts this version's own data back and shows it", async () => {
  const storage = storageOf(old);
  let reloads = 0;
  await settleFailedRollback(storage, asking(async () => failed), async () => {}, () => { reloads += 1; });
  assert.deepEqual(storage.all(), { "fuyu-daily-widgets": "current" });
  assert.equal(reloads, 1);
});

test("a failed install is left to the page that asked for it while that page is open", async () => {
  const storage = storageOf(old);
  const putBackByThePage = async () => {
    storage.removeItem(HOLD);
    storage.setItem("fuyu-daily-widgets", "put back by the page");
  };
  await settleFailedRollback(storage, asking(async () => assert.fail("not asked")), putBackByThePage, () => assert.fail("not reloaded"));
  assert.equal(storage.getItem("fuyu-daily-widgets"), "put back by the page");
});

test("only one of the open windows puts the data back", async () => {
  const storage = storageOf(old);
  let reloads = 0;
  const inWindow = () => settleFailedRollback(storage, asking(async () => failed), async () => {}, () => { reloads += 1; });
  await Promise.all([inWindow(), inWindow()]);
  assert.equal(reloads, 1);
});

test("the island settles a failed install first and windows with unsaved work stay out of it", () => {
  assert.ok(waitBeforeSettling(null) < waitBeforeSettling("translation"));
  assert.equal(waitBeforeSettling("screenshot"), null);
  assert.equal(waitBeforeSettling("pin"), null);
});

const SYNCED = { "fuyu-settings-file-synced": "2:old" };
const BACKUP = { ...SYNCED, "fuyu-locale": "\"en\"", "fuyu-daily-widgets": "old", "fuyu-update-channel": "beta" };
const KEPT = { "fuyu-settings-file-synced": "2:kept", "fuyu-locale": "\"zh-CN\"", "fuyu-daily-widgets": "current", "fuyu-update-channel": "beta" };
const outdated = (more = {}) => async () => ({
  pending: false,
  unfinished: { toVersion: "0.4.0", localStorage: KEPT, outdated: true, putInPlace: BACKUP, ...more },
});

for (const [when, since] of [
  ["exactly as going back left it", {}],
  ["different only in what Fuyu writes by itself", {
    "fuyu-last-page": "\"home\"", "fuyu-first-hints": "{}", "fuyu-agent-hidden-sessions": "{}",
    "fuyu-update-channel": "stable", "fuyu-settings-file-synced": "2:abc", "fuyu-battery-history": "[]", "fuyu-glass-backdrop-default-v1": "1",
    "fuyu-unread-item-tip": "true",
  }],
  ["different only in settings, which come from settings.json anyway", { "fuyu-update-preferences": "{}", "fuyu-locale": "\"ja\"" }],
]) {
  test(`days or a version later the page is still put back when it is ${when}`, async () => {
    const storage = storageOf({ ...BACKUP, ...since, [HOLD]: "0.4.0" });
    assert.equal(await settleRollback(storage, asking(outdated())), true);
    assert.deepEqual(storage.all(), KEPT);
  });
}

for (const [when, since, more] of [
  ["changed", { "fuyu-daily-widgets": "used in between" }, {}],
  ["given something new", { "fuyu-quick-launch": "{\"items\":[1]}" }, {}],
  ["impossible to compare", {}, { putInPlace: undefined }],
]) {
  test(`a page that was ${when} is left alone later and the user is told`, async () => {
    const page = { ...BACKUP, ...since };
    const storage = storageOf({ ...page, [HOLD]: "0.4.0" });
    let told = 0;
    assert.equal(await settleRollback(storage, asking(outdated(more), async () => { told += 1; })), false);
    assert.deepEqual(storage.all(), page);
    assert.equal(told, 1);
  });
}

test("something removed since counts as a change, and failing to tell does not keep the settings held", async (t) => {
  t.mock.method(console, "error", () => {});
  const { "fuyu-daily-widgets": _, ...page } = BACKUP;
  const storage = storageOf({ ...page, [HOLD]: "0.4.0" });
  await settleRollback(storage, asking(outdated(), async () => { throw new Error("busy"); }));
  assert.deepEqual(storage.all(), page);
});

test("an outdated note of another version is none of this page's business", async () => {
  const storage = storageOf({ ...BACKUP, [HOLD]: "0.3.19" });
  await settleRollback(storage, asking(outdated()));
  assert.deepEqual(storage.all(), BACKUP);
});

test("a window that sees only half of what another one puts back says nothing", async () => {
  const storage = storageOf({ ...BACKUP, "fuyu-daily-widgets": "current", [HOLD]: "0.4.0" });
  const theOtherOneFinishes = async () => {
    for (const [key, value] of Object.entries(KEPT)) storage.setItem(key, value);
    storage.removeItem(HOLD);
  };
  assert.equal(await settleRollback(storage, asking(outdated(), undefined, theOtherOneFinishes)), false);
  assert.deepEqual(storage.all(), KEPT);
});

test("after a restore the update channel counts, because a restore never switches it", async () => {
  const id = "pre-update-0.4.0-20261201-100000";
  const storage = storageOf({ ...BACKUP, "fuyu-update-channel": "stable", [HOLD]: id });
  let told = 0;
  await settleRollback(storage, asking(outdated({ toVersion: id }), async () => { told += 1; }));
  assert.equal(storage.getItem("fuyu-update-channel"), "stable");
  assert.equal(told, 1);
});

test("a backup of only the settings left the other data in place, so a page used since stays and nothing is said", async () => {
  const onlySettings = { "fuyu-locale": "\"en\"" };
  const page = { "fuyu-locale": "\"en\"", "fuyu-daily-widgets": "used in between" };
  const storage = storageOf({ ...page, [HOLD]: "0.4.0" });
  assert.equal(await settleRollback(storage, asking(outdated({ putInPlace: onlySettings }))), false);
  assert.deepEqual(storage.all(), page);
  const untouched = storageOf({ ...onlySettings, "fuyu-daily-widgets": "current", "fuyu-update-channel": "beta", [HOLD]: "0.4.0" });
  assert.equal(await settleRollback(untouched, asking(outdated({ putInPlace: onlySettings }))), true);
  assert.deepEqual(untouched.all(), KEPT);
});
