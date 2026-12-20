import assert from "node:assert/strict";
import { test } from "node:test";
import { createDesktopWidgetsStorageSync } from "../../../src/desktop/ui/features/desktop-widgets/storageSync.ts";

function fakeTimers() {
  let nextId = 1;
  const pending = new Map();
  return {
    setTimer(cb, ms) {
      const id = nextId++;
      pending.set(id, { cb, ms });
      return id;
    },
    clearTimer(id) {
      pending.delete(id);
    },
    fireAll() {
      const entries = [...pending.entries()];
      pending.clear();
      for (const [, item] of entries) item.cb();
    },
    count: () => pending.size,
  };
}

function makeSettings(opacity, widgets = [{ id: "todos", size: "m", x: 32, y: 32 }]) {
  return { enabled: true, monitorKey: null, locked: false, opacity, widgets };
}

test("Issue 3: rapid slider saves are debounced into a single host write and own echoes or stale broadcasts do not jump slider values back", async () => {
  const timers = fakeTimers();
  let local = JSON.stringify(makeSettings(80));
  const savedCalls = [];
  const emitted = [];
  const errors = [];

  let hostVersion = 1;
  let hostRaw = local;

  const sync = createDesktopWidgetsStorageSync({
    sourceId: "win-canvas-1",
    debounceMs: 120,
    hasHost: () => true,
    readLocal: () => local,
    writeLocal: (raw) => {
      local = raw;
    },
    loadHost: async () => ({ raw: hostRaw, version: hostVersion, source: null }),
    saveHost: async (raw, opts) => {
      savedCalls.push({ raw, ...opts });
      hostVersion += 1;
      hostRaw = raw;
      return { saved: true, conflict: false, raw: hostRaw, version: hostVersion };
    },
    onChange: (settings) => emitted.push(settings.opacity),
    onError: (kind, error) => errors.push({ kind, error }),
    setTimer: timers.setTimer,
    clearTimer: timers.clearTimer,
  });

  await sync.hydrate();
  assert.equal(sync.state().knownVersion, 1);

  for (const opacity of [78, 76, 74, 72, 70]) {
    sync.save(makeSettings(opacity));
  }
  assert.equal(savedCalls.length, 0);
  assert.equal(timers.count(), 1);

  sync.onIncoming({ raw: JSON.stringify(makeSettings(78)), version: 2, source: "win-canvas-1" });
  assert.equal(sync.load().opacity, 70);

  sync.onIncoming({ raw: JSON.stringify(makeSettings(80)), version: 1, source: "other-window" });
  assert.equal(sync.load().opacity, 70);

  timers.fireAll();
  await Promise.resolve();
  await Promise.resolve();

  assert.equal(savedCalls.length, 1);
  assert.equal(JSON.parse(savedCalls[0].raw).opacity, 70);
  assert.equal(savedCalls[0].source, "win-canvas-1");
  assert.deepEqual(errors, []);
});

test("Issue 3: CAS conflict from host rebases local edits onto concurrent plugin card without losing either side, and surfaces conflict only when retries exhaust", async () => {
  const timers = fakeTimers();
  let local = JSON.stringify(makeSettings(84));
  let hostRaw = local;
  let hostVersion = 3;
  const pluginCardRaw = JSON.stringify(
    makeSettings(84, [
      { id: "todos", size: "m", x: 32, y: 32 },
      { id: "card", pluginId: "@ann/own-a", size: "s", x: 400, y: 32 },
    ]),
  );
  const errors = [];
  let latestUi = null;
  let alwaysConflict = false;

  const sync = createDesktopWidgetsStorageSync({
    sourceId: "win-canvas-1",
    debounceMs: 120,
    hasHost: () => true,
    readLocal: () => local,
    writeLocal: (raw) => {
      local = raw;
    },
    loadHost: async () => ({ raw: hostRaw, version: hostVersion, source: null }),
    saveHost: async (raw, opts) => {
      if (alwaysConflict || opts.expectedVersion !== hostVersion) {
        return { saved: false, conflict: true, raw: hostRaw, version: hostVersion };
      }
      hostVersion += 1;
      hostRaw = raw;
      return { saved: true, conflict: false, raw: hostRaw, version: hostVersion };
    },
    onChange: (settings) => {
      latestUi = settings;
    },
    onError: (kind, error) => errors.push({ kind, error }),
    setTimer: timers.setTimer,
    clearTimer: timers.clearTimer,
  });

  await sync.hydrate();
  hostRaw = pluginCardRaw;
  hostVersion = 4;
  sync.save(makeSettings(50));
  await sync.flush();

  assert.deepEqual(errors, []);
  assert.equal(latestUi.opacity, 50);
  assert.equal(latestUi.widgets.length, 2);
  assert.ok(latestUi.widgets.some((w) => w.id === "card" && w.pluginId === "@ann/own-a"));
  assert.equal(sync.state().knownVersion, 5);

  alwaysConflict = true;
  sync.save(makeSettings(30));
  await sync.flush();
  assert.equal(errors.some((e) => e.kind === "conflict"), true);
});

test("Issue 3: host write failure is logged and rolls UI back to authoritative value", async () => {
  const timers = fakeTimers();
  const realRaw = JSON.stringify(makeSettings(84));
  let local = realRaw;
  const errors = [];
  let latestUi = null;

  const sync = createDesktopWidgetsStorageSync({
    sourceId: "win-canvas-1",
    debounceMs: 120,
    hasHost: () => true,
    readLocal: () => local,
    writeLocal: (raw) => {
      local = raw;
    },
    loadHost: async () => ({ raw: realRaw, version: 2, source: null }),
    saveHost: async () => {
      throw new Error("disk full");
    },
    onChange: (settings) => {
      latestUi = settings;
    },
    onError: (kind, error) => errors.push({ kind, error }),
    setTimer: timers.setTimer,
    clearTimer: timers.clearTimer,
  });

  await sync.hydrate();
  sync.save(makeSettings(20));
  assert.equal(latestUi.opacity, 20);

  await sync.flush();
  assert.equal(errors.some((e) => e.kind === "save-failed"), true);
  assert.equal(latestUi.opacity, 84);
  assert.equal(JSON.parse(local).opacity, 84);
});

test("Issue 2: localStorage QuotaExceededError is reported instead of silently swallowed and oversized layout save is rejected", async () => {
  const timers = fakeTimers();
  const errors = [];
  let latestUi = null;
  const savedCalls = [];

  const sync = createDesktopWidgetsStorageSync({
    sourceId: "win-canvas-1",
    debounceMs: 120,
    hasHost: () => true,
    readLocal: () => null,
    writeLocal: () => {
      throw Object.assign(new Error("QuotaExceededError"), { name: "QuotaExceededError" });
    },
    loadHost: async () => ({ raw: JSON.stringify(makeSettings(84)), version: 1, source: null }),
    saveHost: async (raw) => {
      savedCalls.push(raw);
      return { saved: true, conflict: false, raw, version: 2 };
    },
    onChange: (settings) => {
      latestUi = settings;
    },
    onError: (kind, error) => errors.push({ kind, error }),
    setTimer: timers.setTimer,
    clearTimer: timers.clearTimer,
  });

  await sync.hydrate();
  assert.equal(errors.some((e) => e.kind === "quota"), true);
  assert.equal(latestUi.opacity, 84);

  const huge = makeSettings(
    60,
    Array.from({ length: 24 }, (_, i) => ({
      id: `w-${i}`,
      size: "s",
      x: 16,
      y: 16,
      config: { blob: "z".repeat(12 * 1024) },
    })),
  );
  sync.save(huge);
  assert.equal(errors.some((e) => e.kind === "size"), true);
  assert.equal(savedCalls.length, 0);
});

test("Suspicious (e): hydrate seeds host from pre-existing localStorage when settings.json has no desktop widgets key yet", async () => {
  const timers = fakeTimers();
  const preUpgrade = JSON.stringify(makeSettings(72, [{ id: "todos", size: "m", x: 32, y: 32 }, { id: "weather", size: "s", x: 400, y: 32 }]));
  let local = preUpgrade;
  let hostRaw = null;
  let hostVersion = 0;

  const sync = createDesktopWidgetsStorageSync({
    sourceId: "win-canvas-1",
    debounceMs: 120,
    hasHost: () => true,
    readLocal: () => local,
    writeLocal: (raw) => {
      local = raw;
    },
    loadHost: async () => ({ raw: hostRaw, version: hostVersion, source: null }),
    saveHost: async (raw, opts) => {
      assert.equal(opts.expectedVersion, 0);
      assert.equal(opts.before, null);
      hostRaw = raw;
      hostVersion = 1;
      return { saved: true, conflict: false, raw: hostRaw, version: hostVersion };
    },
    onChange: () => {},
    onError: (kind, error) => assert.fail(`unexpected error ${kind}: ${error}`),
    setTimer: timers.setTimer,
    clearTimer: timers.clearTimer,
  });

  await sync.hydrate();
  assert.equal(hostVersion, 1);
  assert.equal(JSON.parse(hostRaw).widgets.length, 2);
  assert.equal(JSON.parse(hostRaw).opacity, 72);
});

test("New-1: plugin add() and update(config) echoes during debounce do not overwrite CAS baseline and rebase preserves both plugin card/config and user dragged positions", async () => {
  const timers = fakeTimers();
  let hostVersion = 1;
  let hostRaw = JSON.stringify(
    makeSettings(84, [
      { id: "todos", size: "m", x: 32, y: 32 },
      { id: "note", pluginId: "@ann/own-a", size: "s", x: 384, y: 32, config: { count: 1 } },
    ]),
  );
  let local = hostRaw;
  let latestUi = null;
  const errors = [];

  const sync = createDesktopWidgetsStorageSync({
    sourceId: "win-canvas-1",
    debounceMs: 120,
    hasHost: () => true,
    readLocal: () => local,
    writeLocal: (raw) => {
      local = raw;
    },
    loadHost: async () => ({ raw: hostRaw, version: hostVersion, source: null }),
    saveHost: async (raw, opts) => {
      if (opts.expectedVersion !== hostVersion || opts.before !== hostRaw) {
        return { saved: false, conflict: true, raw: hostRaw, version: hostVersion };
      }
      hostVersion += 1;
      hostRaw = raw;
      return { saved: true, conflict: false, raw: hostRaw, version: hostVersion };
    },
    onChange: (settings) => {
      latestUi = settings;
    },
    onError: (kind, error) => errors.push({ kind, error }),
    setTimer: timers.setTimer,
    clearTimer: timers.clearTimer,
  });

  await sync.hydrate();

  sync.save(
    makeSettings(84, [
      { id: "todos", size: "m", x: 160, y: 96 },
      { id: "note", pluginId: "@ann/own-a", size: "s", x: 416, y: 64, config: { count: 1 } },
    ]),
  );

  hostVersion = 2;
  hostRaw = JSON.stringify(
    makeSettings(84, [
      { id: "todos", size: "m", x: 32, y: 32 },
      { id: "note", pluginId: "@ann/own-a", size: "s", x: 384, y: 32, config: { count: 9, tag: "live" } },
      { id: "card2", pluginId: "@ann/own-a", size: "s", x: 640, y: 32, config: { fresh: true } },
    ]),
  );
  sync.onIncoming({ raw: hostRaw, version: hostVersion, source: "host" });

  await sync.flush();

  assert.deepEqual(errors, []);
  const committed = JSON.parse(hostRaw);
  assert.equal(committed.widgets.length, 3);
  const todos = committed.widgets.find((w) => w.id === "todos");
  const note = committed.widgets.find((w) => w.id === "note");
  const card2 = committed.widgets.find((w) => w.id === "card2");
  assert.deepEqual({ x: todos.x, y: todos.y }, { x: 160, y: 96 });
  assert.deepEqual({ x: note.x, y: note.y }, { x: 416, y: 64 });
  assert.deepEqual(note.config, { count: 9, tag: "live" });
  assert.ok(card2);
  assert.deepEqual(card2.config, { fresh: true });
  assert.equal(latestUi.widgets.length, 3);
});

test("New-5: user canvas edits succeed even when external plugin configs already occupy 256 KiB", async () => {
  const timers = fakeTimers();
  const pluginCards = Array.from({ length: 18 }, (_, i) => ({
    id: `ext-${i}`,
    pluginId: `@third/p${i}`,
    size: "s",
    x: 16,
    y: 16,
    hidden: true,
    config: { payload: "p".repeat(15 * 1024) },
  }));
  let hostRaw = JSON.stringify(makeSettings(84, [{ id: "todos", size: "m", x: 32, y: 32 }, ...pluginCards]));
  let hostVersion = 1;
  let local = hostRaw;
  const errors = [];

  const sync = createDesktopWidgetsStorageSync({
    sourceId: "win-canvas-1",
    debounceMs: 120,
    hasHost: () => true,
    readLocal: () => local,
    writeLocal: (raw) => {
      local = raw;
    },
    loadHost: async () => ({ raw: hostRaw, version: hostVersion, source: null }),
    saveHost: async (raw) => {
      hostVersion += 1;
      hostRaw = raw;
      return { saved: true, conflict: false, raw: hostRaw, version: hostVersion };
    },
    onChange: () => {},
    onError: (kind, error) => errors.push({ kind, error }),
    setTimer: timers.setTimer,
    clearTimer: timers.clearTimer,
  });

  await sync.hydrate();
  sync.save(makeSettings(62, [{ id: "todos", size: "m", x: 128, y: 128 }, ...pluginCards]));
  await sync.flush();

  assert.equal(errors.some((e) => e.kind === "size"), false);
  assert.equal(hostVersion, 2);
  assert.equal(JSON.parse(hostRaw).opacity, 62);
  assert.equal(JSON.parse(hostRaw).widgets[0].x, 128);
});
