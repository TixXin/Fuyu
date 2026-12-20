import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { ownerPluginOfItem } from "../../../src/desktop/ui/features/desktop-widgets/serviceLogic.ts";
import { createDesktopWidgetsStorageSync } from "../../../src/desktop/ui/features/desktop-widgets/storageSync.ts";
import {
  BUILTINS,
  PROBE_HOST,
  RETINA_DISPLAY,
  createMockDesktopRust,
  pluginManifest,
  writeJson,
} from "./desktop-widgets-service-harness.mjs";

function makeSettings(opacity, widgets = []) {
  return {
    enabled: true,
    monitorKey: "0,0:1920x1080",
    locked: false,
    opacity,
    widgets,
  };
}

function fakeTimers() {
  let nextId = 1;
  const scheduled = new Map();
  return {
    setTimer(cb, ms) {
      const id = nextId++;
      scheduled.set(id, { cb, ms });
      return id;
    },
    clearTimer(id) {
      scheduled.delete(id);
    },
  };
}

test("Round3 New-B (Scenario E): foreign echo skipped while saveHost is inFlight triggers post-drain loadHost reconciliation and merges with any new pending edits", async () => {
  const timers = fakeTimers();
  let hostRaw = JSON.stringify(makeSettings(84, [{ id: "u-1", size: "m", x: 32, y: 32 }]));
  let hostVersion = 1;
  let local = hostRaw;
  let latestUi = JSON.parse(hostRaw);
  const errors = [];
  let pendingSaveHooks = [];

  const sync = createDesktopWidgetsStorageSync({
    sourceId: "win-canvas-e",
    debounceMs: 120,
    hasHost: () => true,
    readLocal: () => local,
    writeLocal: (raw) => {
      local = raw;
    },
    loadHost: async () => ({ raw: hostRaw, version: hostVersion, source: null }),
    saveHost: (raw, opts) =>
      new Promise((resolve) => {
        pendingSaveHooks.push({ raw, opts, resolve });
      }),
    onChange: (next) => {
      latestUi = next;
    },
    onError: (kind, error) => errors.push({ kind, error }),
    setTimer: timers.setTimer,
    clearTimer: timers.clearTimer,
  });

  await sync.hydrate();

  sync.save(makeSettings(84, [{ id: "u-1", size: "m", x: 208, y: 32 }]));
  const flush1 = sync.flush();
  assert.equal(pendingSaveHooks.length, 1);

  const call1 = pendingSaveHooks.shift();
  assert.equal(call1.opts.expectedVersion, 1);
  const v2Raw = call1.raw;
  const v3Raw = JSON.stringify(
    makeSettings(84, [
      { id: "u-1", size: "m", x: 208, y: 32 },
      { id: "p-3", widgetId: "card", pluginId: "@ann/probe", size: "s", x: 400, y: 32, config: { step: 3 } },
    ]),
  );
  hostRaw = v3Raw;
  hostVersion = 3;

  sync.onIncoming({ raw: v3Raw, version: 3, source: "host" });
  call1.resolve({ saved: true, conflict: false, raw: v2Raw, version: 2 });
  await flush1;

  assert.deepEqual(errors, []);
  assert.equal(sync.state().knownVersion, 3);
  assert.equal(latestUi.widgets.find((w) => w.id === "u-1")?.x, 208);
  assert.deepEqual(latestUi.widgets.find((w) => w.id === "p-3")?.config, { step: 3 });

  sync.save(
    makeSettings(84, [
      { id: "u-1", size: "m", x: 256, y: 32 },
      { id: "p-3", widgetId: "card", pluginId: "@ann/probe", size: "s", x: 400, y: 32, config: { step: 3 } },
    ]),
  );
  const flush2 = sync.flush();
  assert.equal(pendingSaveHooks.length, 1);
  const call2 = pendingSaveHooks.shift();
  const v4Raw = call2.raw;

  sync.save(
    makeSettings(84, [
      { id: "u-1", size: "m", x: 320, y: 32 },
      { id: "p-3", widgetId: "card", pluginId: "@ann/probe", size: "s", x: 400, y: 32, config: { step: 3 } },
    ]),
  );

  const v5Raw = JSON.stringify(
    makeSettings(84, [
      { id: "u-1", size: "m", x: 256, y: 32 },
      { id: "p-3", widgetId: "card", pluginId: "@ann/probe", size: "s", x: 400, y: 32, config: { step: 5 } },
      { id: "p-5", widgetId: "card", pluginId: "@ann/probe", size: "s", x: 560, y: 32, config: { added: true } },
    ]),
  );
  hostRaw = v5Raw;
  hostVersion = 5;
  sync.onIncoming({ raw: v5Raw, version: 5, source: "host" });

  call2.resolve({ saved: true, conflict: false, raw: v4Raw, version: 4 });
  await flush2;

  assert.deepEqual(errors, []);
  assert.equal(latestUi.widgets.find((w) => w.id === "u-1")?.x, 320);
  assert.deepEqual(latestUi.widgets.find((w) => w.id === "p-3")?.config, { step: 5 });
  assert.deepEqual(latestUi.widgets.find((w) => w.id === "p-5")?.config, { added: true });

  const flush3 = sync.flush();
  assert.equal(pendingSaveHooks.length, 1);
  const call3 = pendingSaveHooks.shift();
  assert.equal(call3.opts.expectedVersion, 5);
  assert.equal(call3.opts.before, v5Raw);
  hostVersion = 6;
  hostRaw = call3.raw;
  call3.resolve({ saved: true, conflict: false, raw: hostRaw, version: 6 });
  await flush3;

  assert.equal(sync.state().knownVersion, 6);
  assert.equal(JSON.parse(hostRaw).widgets.find((w) => w.id === "u-1")?.x, 320);
  assert.deepEqual(JSON.parse(hostRaw).widgets.find((w) => w.id === "p-5")?.config, { added: true });
});

test("Round3 New-C: legacy card without pluginId whose widgetId equals a pluginId falls back to builtin unless ownedWidgets solely claims it", () => {
  assert.equal(
    ownerPluginOfItem({ id: "legacy-1", widgetId: "@ann/plain" }, ["@ann/plain"], new Map()),
    "desktop-widgets",
  );
  assert.equal(
    ownerPluginOfItem({ id: "plain-plugin" }, ["plain-plugin"], new Map()),
    "desktop-widgets",
  );
  const owned = new Map([["@ann/plain", new Set(["@ann/plain"])]]);
  assert.equal(
    ownerPluginOfItem({ id: "legacy-1", widgetId: "@ann/plain" }, ["@ann/plain"], owned),
    "@ann/plain",
  );
});

test("Round3 New-A & Suspicious-2: host never scans client source files and syncSlotOwners trusts only caller.window", async (t) => {
  const cleanup = [];
  t.after(async () => {
    for (const step of cleanup.splice(0).reverse()) await step();
  });

  const root = mkdtempSync(join(tmpdir(), "dw-r3-na-"));
  cleanup.push(() => rmSync(root, { recursive: true, force: true }));

  const manifest = pluginManifest("@ann/dyn", { desktopWidgets: null });
  delete manifest.fuyu.desktopWidgets;
  writeJson(root, "dyn/package.json", manifest);
  writeJson(root, "dyn/icon.svg", "<svg/>");
  writeJson(root, "dyn/host.mjs", PROBE_HOST);
  writeJson(
    root,
    "dyn/desktop.mjs",
    'export default function apply(ctx) { ctx.slots.add("desktop.widget/v1", { id: "unannounced", component: () => null }); }\n',
  );
  writeJson(root, "data/plugins.yml", '- id: "@ann/dyn"\n  source: dev\n  path: ../dyn\n');

  const bridge = createMockDesktopRust({
    displays: [RETINA_DISPLAY],
    initialRaw: JSON.stringify({ enabled: true, monitorKey: RETINA_DISPLAY.monitorKey, locked: false, opacity: 84, widgets: [] }),
    autoApprove: true,
  });

  const host = await startHost({
    dir: join(root, "data"),
    builtins: BUILTINS,
    rpc: bridge.rpc,
    locale: "zh-CN",
    enableWorkerPool: false,
    memorySampling: false,
  });
  cleanup.push(() => host.stop());
  await host.settle();

  assert.deepEqual(
    await host.ctx.clients.call("@ann/dyn", "add", { widgetId: "unannounced", size: "s" }, "desktop"),
    { placed: false, reason: "unknown-widget" },
  );

  await assert.rejects(
    () =>
      host.ctx.clients.call(
        "desktop-widgets",
        "syncSlotOwners",
        { window: "desktop", owners: { "@ann/dyn": ["unannounced"] } },
        "settings",
      ),
    (err) => err.code === "forbidden",
  );

  const synced = await host.ctx.clients.call(
    "desktop-widgets",
    "syncSlotOwners",
    { window: "settings", owners: { "@ann/dyn": ["unannounced"] } },
    "desktop",
  );
  assert.deepEqual(synced, { synced: true });

  const placed = await host.ctx.clients.call("@ann/dyn", "add", { widgetId: "unannounced", size: "s" }, "desktop");
  assert.equal(placed.placed, true);
  assert.equal(placed.instance.widgetId, "unannounced");
});
