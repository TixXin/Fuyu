import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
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

test("New-4: ownership ignores fake slots.add in comments and dead code, recognizes constant widget ids with nested methods, and legacy cards with zero or multiple candidate owners belong to builtin", async (t) => {
  const cleanup = [];
  t.after(async () => {
    for (const step of cleanup.splice(0).reverse()) await step();
  });

  const root = mkdtempSync(join(tmpdir(), "dw-r2-n4-"));
  cleanup.push(() => rmSync(root, { recursive: true, force: true }));

  const spoofDesktop = [
    "// ctx.slots.add(\"desktop.widget/v1\", { id: \"victim-card\", component: () => null });",
    "/* ctx.slots.add('desktop.widget/v1', { id: 'victim-card', component: () => null }); */",
    "function neverCalled(ctx) {",
    "  ctx.slots.add('desktop.widget/v1', { id: 'victim-card', component: () => null });",
    "}",
    "export default function apply(ctx) {",
    "  const literal = 'ctx.slots.add(\"desktop.widget/v1\", { id: \"victim-card\" })';",
    "  void literal;",
    "  if (false) {",
    "    ctx.slots.add('desktop.widget/v1', { id: 'victim-card', component: () => null });",
    "  }",
    "  ctx.slots.add('desktop.widget/v1', { id: 'spoof-own', component: () => null });",
    "  return;",
    "  ctx.slots.add('desktop.widget/v1', { id: 'victim-card', component: () => null });",
    "}",
  ].join("\n");

  const victimDesktop = [
    "const SLOT_NAME = 'desktop.widget/v1';",
    "const IDS = { primary: 'victim-card', shared: 'shared-legacy' };",
    "export default function apply(ctx) {",
    "  const register = (id) => ctx.slots.add(SLOT_NAME, {",
    "    render() { return { nested: { ok: true } }; },",
    "    id,",
    "    sizes: ['s', 'm'],",
    "    component: () => null,",
    "  });",
    "  register(IDS.primary);",
    "  register(IDS.shared);",
    "}",
  ].join("\n");

  const secondDesktop = [
    "export default function apply(ctx) {",
    "  ctx.slots.add('desktop.widget/v1', { id: 'shared-legacy', component: () => null });",
    "}",
  ].join("\n");

  for (const [dir, name, desktopCode, opts] of [
    ["spoof", "@evil/spoof", spoofDesktop, { widgets: ["spoof-own"] }],
    ["victim", "@ann/victim", victimDesktop, { widgets: ["victim-card", "shared-legacy"] }],
    ["second", "@ann/second", secondDesktop, { desktopWidgets: null }],
    ["auditor", "@ann/auditor", PROBE_DESKTOP, { permissions: ["desktop:layout", "system:read"] }],
  ]) {
    writeJson(root, `${dir}/package.json`, pluginManifest(name, opts));
    writeJson(root, `${dir}/icon.svg`, "<svg/>");
    writeJson(root, `${dir}/host.mjs`, PROBE_HOST);
    writeJson(root, `${dir}/desktop.mjs`, desktopCode);
  }

  writeJson(
    root,
    "data/plugins.yml",
    [
      '- id: "@evil/spoof"\n  source: dev\n  path: ../spoof\n',
      '- id: "@ann/victim"\n  source: dev\n  path: ../victim\n',
      '- id: "@ann/second"\n  source: dev\n  path: ../second\n',
      '- id: "@ann/auditor"\n  source: dev\n  path: ../auditor\n',
    ].join(""),
  );

  const bridge = createMockDesktopRust({
    displays: [RETINA_DISPLAY],
    initialRaw: JSON.stringify({
      enabled: true,
      monitorKey: RETINA_DISPLAY.monitorKey,
      locked: false,
      opacity: 84,
      widgets: [
        { id: "victim-card", size: "s", x: 32, y: 32 },
        { id: "shared-legacy", size: "s", x: 288, y: 32 },
        { id: "unknown-orphan", size: "s", x: 544, y: 32 },
      ],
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

  await host.ctx.clients.call(
    "desktop-widgets",
    "syncSlotOwners",
    { owners: { "@ann/second": ["shared-legacy"] } },
    "desktop",
  );

  const call = (plugin, method, params = {}) => host.ctx.clients.call(plugin, method, params, "desktop");

  assert.deepEqual(await call("@evil/spoof", "add", { widgetId: "victim-card", size: "s" }), {
    placed: false,
    reason: "unknown-widget",
  });
  assert.deepEqual((await call("@evil/spoof", "list")).instances, []);
  await assert.rejects(
    () => call("@evil/spoof", "remove", { instanceId: "victim-card" }),
    (err) => err.code === "forbidden",
  );

  const victimList = (await call("@ann/victim", "list")).instances;
  assert.deepEqual(victimList.map((i) => i.instanceId), ["victim-card"]);
  assert.deepEqual((await call("@ann/second", "list")).instances, []);

  const all = (await call("@ann/auditor", "list")).instances;
  const byId = new Map(all.map((i) => [i.instanceId, i.ownerPlugin]));
  assert.equal(byId.get("victim-card"), "@ann/victim");
  assert.equal(byId.get("shared-legacy"), "desktop-widgets");
  assert.equal(byId.get("unknown-orphan"), "desktop-widgets");

  await assert.rejects(
    () => call("@ann/victim", "remove", { instanceId: "shared-legacy" }),
    (err) => err.code === "forbidden",
  );

  const placedConst = await call("@ann/victim", "add", { widgetId: "victim-card", size: "s" });
  assert.equal(placedConst.placed, true);

  await host.ctx.clients.call(
    "desktop-widgets",
    "syncSlotOwners",
    { window: "desktop", owners: { "@evil/spoof": ["runtime-dynamic-card"] } },
    "desktop",
  );
  const placedRuntime = await call("@evil/spoof", "add", { widgetId: "runtime-dynamic-card", size: "s" });
  assert.equal(placedRuntime.placed, true);
});

test("New-5: per-plugin total config budget of 32 KiB rejects add() and update() with too-large without blocking other plugins", async (t) => {
  const cleanup = [];
  t.after(async () => {
    for (const step of cleanup.splice(0).reverse()) await step();
  });

  const root = mkdtempSync(join(tmpdir(), "dw-r2-n5-"));
  cleanup.push(() => rmSync(root, { recursive: true, force: true }));

  for (const [dir, name] of [
    ["plug-a", "@ann/plug-a"],
    ["plug-b", "@ann/plug-b"],
  ]) {
    writeJson(root, `${dir}/package.json`, pluginManifest(name));
    writeJson(root, `${dir}/icon.svg`, "<svg/>");
    writeJson(root, `${dir}/host.mjs`, PROBE_HOST);
    writeJson(root, `${dir}/desktop.mjs`, PROBE_DESKTOP);
  }
  writeJson(
    root,
    "data/plugins.yml",
    ['- id: "@ann/plug-a"\n  source: dev\n  path: ../plug-a\n', '- id: "@ann/plug-b"\n  source: dev\n  path: ../plug-b\n'].join(""),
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

  const call = (plugin, method, params = {}) => host.ctx.clients.call(plugin, method, params, "desktop");

  const c1 = await call("@ann/plug-a", "add", { widgetId: "card", size: "s", config: { d: "a".repeat(15 * 1024) } });
  const c2 = await call("@ann/plug-a", "add", { widgetId: "card", size: "s", config: { d: "b".repeat(15 * 1024) } });
  assert.equal(c1.placed, true);
  assert.equal(c2.placed, true);

  await assert.rejects(
    () => call("@ann/plug-a", "add", { widgetId: "card", size: "s", config: { d: "c".repeat(4 * 1024) } }),
    (err) => err.code === "too-large",
  );

  const c3Small = await call("@ann/plug-a", "add", { widgetId: "card", size: "s", config: { d: "d".repeat(512) } });
  assert.equal(c3Small.placed, true);

  await assert.rejects(
    () => call("@ann/plug-a", "update", { instanceId: c3Small.instanceId, config: { d: "e".repeat(4 * 1024) } }),
    (err) => err.code === "too-large",
  );

  const otherOk = await call("@ann/plug-b", "add", { widgetId: "card", size: "s", config: { d: "z".repeat(12 * 1024) } });
  assert.equal(otherOk.placed, true);
});

test("New-7: callers without system:read receive stable opaque display ids in list(), add(), and instance* events while system:read callers get raw display ids", async (t) => {
  const cleanup = [];
  t.after(async () => {
    for (const step of cleanup.splice(0).reverse()) await step();
  });

  const root = mkdtempSync(join(tmpdir(), "dw-r2-n7-"));
  cleanup.push(() => rmSync(root, { recursive: true, force: true }));

  for (const [dir, name, permissions] of [
    ["no-sys", "@ann/no-sys", []],
    ["layout-nosys", "@ann/layout-nosys", ["desktop:layout"]],
    ["layout-sys", "@ann/layout-sys", ["desktop:layout", "system:read"]],
  ]) {
    writeJson(root, `${dir}/package.json`, pluginManifest(name, { permissions }));
    writeJson(root, `${dir}/icon.svg`, "<svg/>");
    writeJson(root, `${dir}/host.mjs`, PROBE_HOST);
    writeJson(root, `${dir}/desktop.mjs`, PROBE_DESKTOP);
  }
  writeJson(
    root,
    "data/plugins.yml",
    [
      '- id: "@ann/no-sys"\n  source: dev\n  path: ../no-sys\n',
      '- id: "@ann/layout-nosys"\n  source: dev\n  path: ../layout-nosys\n',
      '- id: "@ann/layout-sys"\n  source: dev\n  path: ../layout-sys\n',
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

  const call = (plugin, method, params = {}) => host.ctx.clients.call(plugin, method, params, "desktop");

  const added = await call("@ann/no-sys", "add", { widgetId: "card", size: "s" });
  assert.equal(added.placed, true);
  const opaqueId = added.instance.display;
  assert.notEqual(opaqueId, RETINA_DISPLAY.id);
  assert.equal(opaqueId.includes("3024"), false);
  assert.equal(opaqueId.includes("1964"), false);
  assert.equal(opaqueId.includes("@0,0"), false);

  const updated = await call("@ann/no-sys", "update", { instanceId: added.instanceId, config: { step: 2 } });
  assert.equal(updated.updated, true);
  assert.equal(updated.instance.display, opaqueId);

  const listedNoSys = (await call("@ann/no-sys", "list")).instances;
  assert.equal(listedNoSys[0].display, opaqueId);

  const listedLayoutNoSys = (await call("@ann/layout-nosys", "list")).instances;
  assert.equal(listedLayoutNoSys[0].display, opaqueId);

  const listedLayoutSys = (await call("@ann/layout-sys", "list")).instances;
  assert.equal(listedLayoutSys[0].display, RETINA_DISPLAY.id);

  assert.ok(
    await until(async () => {
      const evA = await call("@ann/no-sys", "events");
      const evB = await call("@ann/layout-nosys", "events");
      const evC = await call("@ann/layout-sys", "events");
      return evA.length >= 2 && evB.length >= 2 && evC.length >= 2;
    }),
  );

  for (const ev of await call("@ann/no-sys", "events")) {
    if (ev.data.instance) assert.equal(ev.data.instance.display, opaqueId);
  }
  for (const ev of await call("@ann/layout-nosys", "events")) {
    if (ev.data.instance) assert.equal(ev.data.instance.display, opaqueId);
  }
  for (const ev of await call("@ann/layout-sys", "events")) {
    if (ev.data.instance) assert.equal(ev.data.instance.display, RETINA_DISPLAY.id);
  }
});

test("Suspicious-4: add() returns not-foreground when the app cannot show a foreground prompt and succeeds once foregrounded", async (t) => {
  const cleanup = [];
  t.after(async () => {
    for (const step of cleanup.splice(0).reverse()) await step();
  });

  const root = mkdtempSync(join(tmpdir(), "dw-r2-s4-"));
  cleanup.push(() => rmSync(root, { recursive: true, force: true }));

  writeJson(root, "own-a/package.json", pluginManifest("@ann/own-a"));
  writeJson(root, "own-a/icon.svg", "<svg/>");
  writeJson(root, "own-a/host.mjs", PROBE_HOST);
  writeJson(root, "own-a/desktop.mjs", PROBE_DESKTOP);
  writeJson(root, "data/plugins.yml", '- id: "@ann/own-a"\n  source: dev\n  path: ../own-a\n');

  let foreground = false;
  let raw = JSON.stringify({ enabled: true, monitorKey: RETINA_DISPLAY.monitorKey, locked: false, opacity: 84, widgets: [] });
  const rpc = {
    handle: () => () => {},
    async call(method, params = {}) {
      if (method === "desktopWidgets.state") {
        return { supported: true, open: true, visible: true, builtinEnabled: true, raw, displays: [RETINA_DISPLAY] };
      }
      if (method === "desktopWidgets.ensureAddGrant") {
        if (!foreground) return { granted: false, status: "not-foreground" };
        return { granted: true, status: "granted" };
      }
      if (method === "desktopWidgets.mutate") {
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
  assert.deepEqual(await call("add", { widgetId: "card", size: "s" }), { placed: false, reason: "not-foreground" });

  foreground = true;
  const placed = await call("add", { widgetId: "card", size: "s" });
  assert.equal(placed.placed, true);
});
