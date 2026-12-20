import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { ownerPluginOfItem, planAddWidget, planUpdateWidget, validateAddParams } from "../../../src/desktop/ui/features/desktop-widgets/serviceLogic.ts";
import {
  BUILTINS,
  PROBE_DESKTOP,
  PROBE_HOST,
  RETINA_DISPLAY,
  SECOND_DISPLAY,
  createMockDesktopRust,
  pluginManifest,
  until,
  writeJson,
} from "./desktop-widgets-service-harness.mjs";

test("Issue 5: server rejects builtin/unowned widgetIds and add() does not force enabled: true", async (t) => {
  const cleanup = [];
  t.after(async () => {
    for (const step of cleanup.splice(0).reverse()) await step();
  });

  const root = mkdtempSync(join(tmpdir(), "dw-review-i5-"));
  cleanup.push(() => rmSync(root, { recursive: true, force: true }));

  writeJson(root, "own-a/package.json", pluginManifest("@ann/own-a"));
  writeJson(root, "own-a/icon.svg", "<svg/>");
  writeJson(root, "own-a/host.mjs", PROBE_HOST);
  writeJson(root, "own-a/desktop.mjs", PROBE_DESKTOP);
  writeJson(root, "data/plugins.yml", '- id: "@ann/own-a"\n  source: dev\n  path: ../own-a\n');

  const bridge = createMockDesktopRust({
    displays: [RETINA_DISPLAY],
    initialRaw: JSON.stringify({
      enabled: false,
      monitorKey: RETINA_DISPLAY.monitorKey,
      locked: false,
      opacity: 84,
      widgets: [],
    }),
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

  const call = (method, params = {}) => host.ctx.clients.call("@ann/own-a", method, params, "desktop");

  assert.deepEqual(await call("add", { widgetId: "todos", size: "m" }), { placed: false, reason: "unknown-widget" });
  assert.deepEqual(await call("add", { widgetId: "not-my-widget", size: "s" }), { placed: false, reason: "unknown-widget" });

  const added = await call("add", { widgetId: "card", size: "s" });
  assert.equal(added.placed, true);
  const stored = JSON.parse(bridge.getRaw());
  assert.equal(stored.enabled, false);
  assert.equal(stored.widgets.length, 1);
  assert.equal(stored.widgets[0].id, "card");
});

test("Issue 6: status() omits displays unless caller declares system:read", async (t) => {
  const cleanup = [];
  t.after(async () => {
    for (const step of cleanup.splice(0).reverse()) await step();
  });

  const root = mkdtempSync(join(tmpdir(), "dw-review-i6-"));
  cleanup.push(() => rmSync(root, { recursive: true, force: true }));

  writeJson(root, "no-sys/package.json", pluginManifest("@ann/no-sys"));
  writeJson(root, "no-sys/icon.svg", "<svg/>");
  writeJson(root, "no-sys/host.mjs", PROBE_HOST);
  writeJson(root, "no-sys/desktop.mjs", PROBE_DESKTOP);

  writeJson(root, "with-sys/package.json", pluginManifest("@ann/with-sys", { permissions: ["system:read"] }));
  writeJson(root, "with-sys/icon.svg", "<svg/>");
  writeJson(root, "with-sys/host.mjs", PROBE_HOST);
  writeJson(root, "with-sys/desktop.mjs", PROBE_DESKTOP);

  writeJson(
    root,
    "data/plugins.yml",
    [
      '- id: "@ann/no-sys"\n  source: dev\n  path: ../no-sys\n',
      '- id: "@ann/with-sys"\n  source: dev\n  path: ../with-sys\n',
    ].join(""),
  );

  const bridge = createMockDesktopRust({
    displays: [RETINA_DISPLAY, SECOND_DISPLAY],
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

  const statusNoSys = await host.ctx.clients.call("@ann/no-sys", "status", {}, "desktop");
  assert.equal("displays" in statusNoSys, false);
  assert.equal(statusNoSys.enabled, true);

  const statusWithSys = await host.ctx.clients.call("@ann/with-sys", "status", {}, "desktop");
  assert.equal(statusWithSys.displays.length, 2);
  assert.equal(statusWithSys.displays[0].name, RETINA_DISPLAY.name);
});

test("Issue 2: config and total layout size limits reject oversized payloads with too-large", () => {
  const hugeConfig = { blob: "x".repeat(20 * 1024) };
  assert.throws(
    () => validateAddParams({ widgetId: "card", config: hugeConfig }),
    (error) => error.code === "too-large",
  );

  const existing = {
    enabled: true,
    monitorKey: RETINA_DISPLAY.monitorKey,
    locked: false,
    opacity: 84,
    widgets: Array.from({ length: 20 }, (_, i) => ({
      id: `other-${i}`,
      pluginId: `@other/p${i}`,
      size: "s",
      x: 16,
      y: 16,
      hidden: true,
      config: { pad: "a".repeat(13 * 1024) },
    })),
  };
  const validSmall = validateAddParams({ widgetId: "card", config: { pad: "b".repeat(8 * 1024) } });
  assert.throws(
    () =>
      planAddWidget({
        raw: JSON.stringify(existing),
        callerPlugin: "@ann/own-a",
        validated: validSmall,
        displays: [RETINA_DISPLAY],
        knownPluginIds: ["@ann/own-a"],
      }),
    (error) => error.code === "too-large",
  );

  const singleRaw = JSON.stringify({
    enabled: true,
    monitorKey: RETINA_DISPLAY.monitorKey,
    locked: false,
    opacity: 84,
    widgets: [{ id: "card", pluginId: "@ann/own-a", size: "s", x: 16, y: 16 }],
  });
  assert.throws(
    () =>
      planUpdateWidget({
        raw: singleRaw,
        callerPlugin: "@ann/own-a",
        hasLayoutPermission: false,
        params: { instanceId: "card", config: hugeConfig },
        displays: [RETINA_DISPLAY],
        knownPluginIds: ["@ann/own-a"],
      }),
    (error) => error.code === "too-large",
  );
});

test("Suspicious (a): short-named plugin cannot claim builtin widgets by prefix guessing", () => {
  assert.equal(ownerPluginOfItem({ id: "water" }, ["@evil/water"]), "desktop-widgets");
  assert.equal(ownerPluginOfItem({ id: "focus-stats" }, ["@evil/focus"]), "desktop-widgets");
  assert.equal(ownerPluginOfItem({ id: "session-count" }, ["@evil/session"]), "desktop-widgets");
  assert.equal(ownerPluginOfItem({ id: "clipboard-recent" }, ["@evil/clipboard"]), "desktop-widgets");
  assert.equal(ownerPluginOfItem({ id: "daily-habit" }, ["@evil/daily"]), "desktop-widgets");
});

test("Issue 1: concurrent add() from same plugin rejects immediately with pending-confirmation while async prompt resolves via event without blocking other calls", async (t) => {
  const cleanup = [];
  t.after(async () => {
    for (const step of cleanup.splice(0).reverse()) await step();
  });

  const root = mkdtempSync(join(tmpdir(), "dw-review-i1-"));
  cleanup.push(() => rmSync(root, { recursive: true, force: true }));

  writeJson(root, "own-a/package.json", pluginManifest("@ann/own-a"));
  writeJson(root, "own-a/icon.svg", "<svg/>");
  writeJson(root, "own-a/host.mjs", PROBE_HOST);
  writeJson(root, "own-a/desktop.mjs", PROBE_DESKTOP);
  writeJson(root, "data/plugins.yml", '- id: "@ann/own-a"\n  source: dev\n  path: ../own-a\n');

  let raw = JSON.stringify({ enabled: true, monitorKey: RETINA_DISPLAY.monitorKey, locked: false, opacity: 84, widgets: [] });
  let requestSeq = 0;
  let promptCalls = 0;
  const handlers = new Map();
  let lastRequestId = null;

  const rpc = {
    handle(method, fn) {
      handlers.set(method, fn);
      return () => handlers.delete(method);
    },
    async call(method, params = {}) {
      if (method === "desktopWidgets.state") {
        return { supported: true, open: true, visible: true, builtinEnabled: true, raw, displays: [RETINA_DISPLAY] };
      }
      if (method === "desktopWidgets.mutate") {
        if ((params.before ?? null) !== raw) return { conflict: true, current: raw };
        raw = params.after;
        return { conflict: false, current: raw };
      }
      if (method === "desktopWidgets.ensureAddGrant") {
        promptCalls += 1;
        requestSeq += 1;
        lastRequestId = requestSeq;
        return { granted: false, status: "prompting", requestId: lastRequestId };
      }
      if (method === "pluginKernel.syncHotkeys") return null;
      throw Object.assign(new Error(`no method ${method}`), { code: "no-method" });
    },
  };

  const host = await startHost({
    dir: join(root, "data"),
    builtins: BUILTINS,
    rpc,
    locale: "zh-CN",
    enableWorkerPool: false,
    memorySampling: false,
  });
  cleanup.push(() => host.stop());
  await host.settle();

  const call = (method, params = {}) => host.ctx.clients.call("@ann/own-a", method, params, "desktop");

  const firstAdd = call("add", { widgetId: "card", size: "s" });
  assert.ok(await until(() => promptCalls === 1 && lastRequestId !== null));

  await assert.rejects(
    () => call("add", { widgetId: "card", size: "s" }),
    (error) => error.code === "pending-confirmation",
  );
  assert.equal(promptCalls, 1);

  const listWhileWaiting = await call("list");
  assert.deepEqual(listWhileWaiting.instances, []);

  handlers.get("event")?.({
    name: "desktopWidgets.grantDecision",
    data: { pluginId: "@ann/own-a", requestId: lastRequestId, granted: true },
  });

  const placed = await firstAdd;
  assert.equal(placed.placed, true);
  assert.equal(placed.instance.widgetId, "card");
});

test("Suspicious (e): add() waits for startup settings bootstrap instead of overwriting pre-existing localStorage layout", async (t) => {
  const cleanup = [];
  t.after(async () => {
    for (const step of cleanup.splice(0).reverse()) await step();
  });

  const root = mkdtempSync(join(tmpdir(), "dw-review-se-"));
  cleanup.push(() => rmSync(root, { recursive: true, force: true }));

  writeJson(root, "own-a/package.json", pluginManifest("@ann/own-a"));
  writeJson(root, "own-a/icon.svg", "<svg/>");
  writeJson(root, "own-a/host.mjs", PROBE_HOST);
  writeJson(root, "own-a/desktop.mjs", PROBE_DESKTOP);
  writeJson(root, "data/plugins.yml", '- id: "@ann/own-a"\n  source: dev\n  path: ../own-a\n');

  let raw = null;
  let bootstrapping = true;
  const handlers = new Map();
  let mutateCalls = 0;
  let stateReads = 0;

  const rpc = {
    handle(method, fn) {
      handlers.set(method, fn);
      return () => handlers.delete(method);
    },
    async call(method, params = {}) {
      if (method === "desktopWidgets.state") {
        stateReads += 1;
        return {
          supported: true,
          open: false,
          visible: false,
          builtinEnabled: true,
          raw,
          bootstrapping,
          displays: [RETINA_DISPLAY],
        };
      }
      if (method === "desktopWidgets.ensureAddGrant") {
        return { granted: true, status: "granted" };
      }
      if (method === "desktopWidgets.mutate") {
        mutateCalls += 1;
        if (bootstrapping && raw === null) {
          throw Object.assign(new Error("bootstrapping"), { code: "not-ready" });
        }
        if ((params.before ?? null) !== raw) return { conflict: true, current: raw };
        raw = params.after;
        return { conflict: false, current: raw };
      }
      if (method === "pluginKernel.syncHotkeys") return null;
      throw Object.assign(new Error(`no method ${method}`), { code: "no-method" });
    },
  };

  const host = await startHost({
    dir: join(root, "data"),
    builtins: BUILTINS,
    rpc,
    locale: "zh-CN",
    enableWorkerPool: false,
    memorySampling: false,
  });
  cleanup.push(() => host.stop());
  await host.settle();

  const call = (method, params = {}) => host.ctx.clients.call("@ann/own-a", method, params, "desktop");
  const initialReads = stateReads;
  const addPromise = call("add", { widgetId: "card", size: "s" });

  assert.ok(await until(() => stateReads > initialReads));
  raw = JSON.stringify({
    enabled: true,
    monitorKey: RETINA_DISPLAY.monitorKey,
    locked: false,
    opacity: 84,
    widgets: [{ id: "todos", size: "m", x: 32, y: 32 }],
  });
  bootstrapping = false;
  handlers.get("event")?.({ name: "settings.changed", data: { keys: ["fuyu-desktop-widgets"] } });

  const placed = await addPromise;
  assert.equal(placed.placed, true);
  assert.ok(mutateCalls >= 1);
  const stored = JSON.parse(raw);
  assert.equal(stored.widgets.length, 2);
  assert.ok(stored.widgets.some((w) => w.id === "todos"));
  assert.ok(stored.widgets.some((w) => w.id === "card"));
});
