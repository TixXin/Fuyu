import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { EXPERIMENTAL_SERVICES, PEER_WINDOW } from "@fuyu/plugin-base/protocol";
import { NON_REPLACEABLE_SERVICES } from "../../../packages/plugin-base/src/host/builtins.mjs";
import { PeerLink } from "../../../packages/plugin-base/src/host/peer.mjs";
import { openWindowSocket } from "../../../packages/plugin-base/src/host/sockets.mjs";
import {
  BUILTINS,
  PROBE_DESKTOP,
  PROBE_HOST,
  RETINA_DISPLAY,
  SECOND_DISPLAY,
  SERVICES,
  TINY_DISPLAY,
  createMockDesktopRust,
  pluginManifest,
  until,
  writeJson,
} from "./desktop-widgets-service-harness.mjs";

test("fuyu.desktop-widgets/v1 is experimental, non-replaceable, works headlessly, aligns display ids with system-control/v1, and enforces Pillar 1 permissions, consent, 8-card limit, non-destructive no-space, and lock", async (t) => {
  const cleanup = [];
  t.after(async () => {
    for (const step of cleanup.splice(0).reverse()) await step();
  });

  assert.ok(EXPERIMENTAL_SERVICES.includes("fuyu.desktop-widgets/v1"));
  assert.ok(NON_REPLACEABLE_SERVICES.includes("fuyu.desktop-widgets/v1"));

  const root = mkdtempSync(join(tmpdir(), "dw-svc-p1-"));
  cleanup.push(() => rmSync(root, { recursive: true, force: true }));

  for (const [dir, name, opts] of [
    ["own-a", "@ann/own-a", {}],
    ["own-b", "@ann/own-b", {}],
    ["layout-mgr", "@ann/layout-mgr", { permissions: ["desktop:layout", "system:read"] }],
    ["no-slot", "@ann/no-slot", { slots: [], withClient: false }],
  ]) {
    writeJson(root, `${dir}/package.json`, pluginManifest(name, opts));
    writeJson(root, `${dir}/icon.svg`, "<svg/>");
    writeJson(root, `${dir}/host.mjs`, PROBE_HOST);
    if (opts.withClient !== false) writeJson(root, `${dir}/desktop.mjs`, PROBE_DESKTOP);
  }

  writeJson(
    root,
    "data/plugins.yml",
    [
      '- id: "@ann/own-a"\n  source: dev\n  path: ../own-a\n',
      '- id: "@ann/own-b"\n  source: dev\n  path: ../own-b\n',
      '- id: "@ann/layout-mgr"\n  source: dev\n  path: ../layout-mgr\n',
      '- id: "@ann/no-slot"\n  source: dev\n  path: ../no-slot\n',
    ].join(""),
  );

  const initialSettings = {
    enabled: false,
    monitorKey: "0,0:1512x982",
    locked: false,
    opacity: 84,
    widgets: [
      { id: "todos", size: "m", x: 32, y: 32 },
      { id: "clock", monitorKey: TINY_DISPLAY.monitorKey, size: "m", x: 16, y: 16, width: 320, height: 208 },
    ],
  };
  const bridge = createMockDesktopRust({
    displays: [RETINA_DISPLAY, SECOND_DISPLAY, TINY_DISPLAY],
    initialRaw: JSON.stringify(initialSettings),
    autoApprove: false,
  });

  const host = await startHost({
    dir: join(root, "data"),
    builtins: BUILTINS,
    rpc: bridge.rpc,
    locale: "zh-CN",
    enableWorkerPool: false,
    memorySampling: false,
    accessSaveMs: 60_000,
  });
  cleanup.push(() => host.stop());
  await host.settle();

  const call = (plugin, method, params = {}) => host.ctx.clients.call(plugin, method, params, "desktop");

  const status = await call("@ann/own-a", "status");
  const statusWithSys = await call("@ann/layout-mgr", "status");
  const sysDisplays = await bridge.rpc.call("systemControl.displays");
  assert.equal(status.supported, true);
  assert.equal(status.enabled, false);
  assert.equal(status.visible, false);
  assert.equal("displays" in status, false);
  assert.deepEqual(statusWithSys.displays, sysDisplays);

  assert.deepEqual((await call("@ann/own-a", "list")).instances, []);
  const allForLayout = (await call("@ann/layout-mgr", "list")).instances;
  assert.equal(allForLayout.length, 2);
  assert.equal(allForLayout[0].instanceId, "todos");
  assert.equal(allForLayout[0].ownerPlugin, "desktop-widgets");
  assert.equal(allForLayout[0].display, RETINA_DISPLAY.id);

  assert.deepEqual(await call("@ann/no-slot", "add", { widgetId: "card" }), { placed: false, reason: "unknown-widget" });

  assert.deepEqual(await call("@ann/own-a", "add", { widgetId: "card", size: "s" }), { placed: false, reason: "denied" });
  assert.equal(bridge.grantPrompts.length, 1);
  assert.equal(bridge.grantPrompts[0].pluginName, "组件-@ann/own-a");

  bridge.setAutoApprove(true);
  const placed1 = await call("@ann/own-a", "add", { widgetId: "card", size: "s", config: { note: "first" } });
  assert.equal(placed1.placed, true);
  assert.equal(placed1.instance.ownerPlugin, "@ann/own-a");
  assert.notEqual(placed1.instance.display, RETINA_DISPLAY.id);
  assert.equal(placed1.instance.display.startsWith("disp_"), true);
  assert.deepEqual(placed1.instance.config, { note: "first" });
  assert.equal(bridge.grantPrompts.length, 2);

  for (let i = 2; i <= 8; i += 1) {
    const res = await call("@ann/own-a", "add", { widgetId: "card", size: "s", display: SECOND_DISPLAY.id });
    assert.equal(res.placed, true);
  }
  assert.equal(bridge.grantPrompts.length, 2);
  assert.deepEqual(await call("@ann/own-a", "add", { widgetId: "card", size: "s" }), { placed: false, reason: "limit" });

  const beforeFullRaw = bridge.getRaw();
  assert.deepEqual(await call("@ann/own-b", "add", { widgetId: "card", size: "m", display: TINY_DISPLAY.id }), {
    placed: false,
    reason: "no-space",
  });
  assert.equal(bridge.getRaw(), beforeFullRaw);

  await assert.rejects(() => call("@ann/own-b", "update", { instanceId: placed1.instanceId, hidden: true }), /cannot update/);
  await assert.rejects(() => call("@ann/own-b", "remove", { instanceId: placed1.instanceId }), /cannot remove/);
  await assert.rejects(() => call("@ann/own-a", "remove", { instanceId: "todos" }), /cannot remove/);

  const parsedLocked = JSON.parse(bridge.getRaw());
  parsedLocked.locked = true;
  bridge.setExternalRaw(JSON.stringify(parsedLocked));
  assert.ok(await until(async () => (await call("@ann/own-a", "status")).locked === true));

  assert.deepEqual(await call("@ann/own-a", "update", { instanceId: placed1.instanceId, bounds: { x: 64, y: 64 } }), { updated: false, reason: "locked" });
  assert.deepEqual(await call("@ann/layout-mgr", "update", { instanceId: placed1.instanceId, display: SECOND_DISPLAY.id }), { updated: false, reason: "locked" });

  const cfgUpdate = await call("@ann/own-a", "update", { instanceId: placed1.instanceId, config: { note: "while-locked" }, hidden: true });
  assert.equal(cfgUpdate.updated, true);
  assert.equal(cfgUpdate.instance.hidden, true);
  assert.deepEqual(cfgUpdate.instance.config, { note: "while-locked" });

  const mgrRemoved = await call("@ann/layout-mgr", "remove", { instanceId: placed1.instanceId });
  assert.deepEqual(mgrRemoved, { removed: true });
  assert.ok(
    await until(async () => {
      const a = await call("@ann/own-a", "events");
      const m = await call("@ann/layout-mgr", "events");
      return (
        a.some((e) => e.type === "instanceRemoved" && e.data.instanceId === placed1.instanceId) &&
        m.some((e) => e.type === "instanceRemoved" && e.data.instanceId === placed1.instanceId)
      );
    }),
  );

  const ownAEvents = await call("@ann/own-a", "events");
  const ownBEvents = await call("@ann/own-b", "events");
  const mgrEvents = await call("@ann/layout-mgr", "events");
  assert.ok(ownAEvents.some((e) => e.type === "instanceAdded" && e.data.instanceId === placed1.instanceId));
  assert.ok(ownAEvents.some((e) => e.type === "instanceChanged" && e.data.change === "visibility" && e.data.instanceId === placed1.instanceId));
  assert.ok(ownAEvents.some((e) => e.type === "instanceRemoved" && e.data.instanceId === placed1.instanceId));
  assert.deepEqual(ownBEvents, []);
  assert.ok(mgrEvents.some((e) => e.type === "instanceRemoved" && e.data.instanceId === placed1.instanceId));

  const accessSummary = host.access("@ann/own-a").kinds.services.find((s) => s.name === "fuyu.desktop-widgets/v1");
  assert.ok(accessSummary, JSON.stringify(host.access("@ann/own-a")));
  for (const detail of ["status", "list", "add", "update", "on(instanceAdded)", "on(instanceRemoved)", "on(instanceChanged)"]) {
    assert.ok(accessSummary.detail.includes(detail), `missing ${detail} in ${JSON.stringify(accessSummary.detail)}`);
  }
});

test("Pillar 2 & 3: verified official @fuyu/* runs in the isolated official worker domain while restricted-tier manual plugins and official plugins both run through full permission, grant, and ownership checks with no shortcuts", async (t) => {
  const cleanup = [];
  t.after(async () => {
    for (const step of cleanup.splice(0).reverse()) await step();
  });

  const root = mkdtempSync(join(tmpdir(), "dw-svc-p2-"));
  cleanup.push(() => rmSync(root, { recursive: true, force: true }));

  writeJson(root, "official-probe/package.json", pluginManifest("@fuyu/official-widget-probe"));
  writeJson(root, "official-probe/icon.svg", "<svg/>");
  writeJson(root, "official-probe/host.mjs", PROBE_HOST);
  writeJson(root, "official-probe/desktop.mjs", PROBE_DESKTOP);

  const verifiedMainManifest = pluginManifest("@fuyu/verified-main-probe", { experimental: [], withClient: false, slots: [] });
  verifiedMainManifest.fuyu.inject = { required: ["clients"] };
  writeJson(root, "data/packages/@fuyu/verified-main-probe/package.json", verifiedMainManifest);
  writeJson(root, "data/packages/@fuyu/verified-main-probe/icon.svg", "<svg/>");
  writeJson(root, "data/packages/@fuyu/verified-main-probe/host.mjs", "export function apply() {}\n");

  const manualHostCode = `import { fuyuDesktopWidgetsV1 } from ${JSON.stringify(SERVICES)};
export const inject = ["clients"];
export function apply(ctx) {
  ctx.clients.handle("tryGet", () => {
    try {
      ctx.services.get(fuyuDesktopWidgetsV1);
      return { ok: true };
    } catch (error) {
      return { ok: false, code: error.code };
    }
  });
}
`;
  const manualManifest = pluginManifest("@ann/manual-sneaky", { permissions: ["desktop:layout"], experimental: [] });
  manualManifest.fuyu.inject = { required: ["clients"], optional: ["fuyu.desktop-widgets/v1"] };
  writeJson(root, "data/packages/@ann/manual-sneaky/package.json", manualManifest);
  writeJson(root, "data/packages/@ann/manual-sneaky/icon.svg", "<svg/>");
  writeJson(root, "data/packages/@ann/manual-sneaky/host.mjs", manualHostCode);
  writeJson(root, "data/packages/@ann/manual-sneaky/desktop.mjs", PROBE_DESKTOP);

  writeJson(
    root,
    "data/plugins.yml",
    [
      '- id: "@fuyu/verified-main-probe"\n  source: market\n  official: true\n',
      '- id: "@fuyu/official-widget-probe"\n  source: dev\n  path: ../official-probe\n',
      '- id: "@ann/manual-sneaky"\n  source: manual\n',
    ].join(""),
  );

  const bridge = createMockDesktopRust({
    initialRaw: JSON.stringify({
      enabled: true,
      monitorKey: "0,0:1512x982",
      locked: false,
      opacity: 84,
      widgets: [{ id: "todos", size: "m", x: 32, y: 32 }],
    }),
    autoApprove: false,
  });

  const mainHost = await startHost({
    dir: join(root, "data"),
    builtins: BUILTINS,
    rpc: bridge.rpc,
    tier: "main",
    memorySampling: false,
    accessSaveMs: 60_000,
  });
  cleanup.push(() => mainHost.stop());
  await mainHost.settle();

  const server = await openWindowSocket({
    origins: ["tauri://localhost"],
    snapshot: () => ({ plugins: mainHost.status(), clients: mainHost.clients(), services: mainHost.services() }),
    onSubscriberClose: (subscriber) => mainHost.serviceHub.dropSubscriber(subscriber),
    onPeerClose: (scope) => mainHost.peer?.gone(scope),
    onCall: (method, params, win, plugin, peer) => {
      if (peer) return mainHost.peer.call(method, params, mainHost.serviceHub, peer);
      if (method === "plugin.call") return mainHost.ctx.clients.call(plugin ?? params?.plugin, params?.method, params?.params, win);
      return mainHost.serviceHub.windowCall(method, params, win, plugin);
    },
  });
  cleanup.push(() => server.close());

  mainHost.peer.attach(server, mainHost.restrictedIds, { serviceHub: mainHost.serviceHub });
  mainHost.serviceHub.attachWindows({
    connected: () => [...server.subscribers(), ...(server.peerConnected() ? [PEER_WINDOW] : [])],
    publish: (name, data, options) => server.publish(name, data, options),
  });

  const link = new PeerLink({ port: server.port, token: server.issuePeerToken() });
  cleanup.push(() => link.close());
  await link.open();
  link.setRemoteServices(["fuyu.desktop-widgets/v1"]);

  const restrictedHost = await startHost({ dir: join(root, "data"), tier: "restricted", remote: link, memorySampling: false });
  cleanup.push(() => restrictedHost.stop());
  link.host = restrictedHost;
  await restrictedHost.settle();

  const mainStatuses = mainHost.status();
  assert.equal(mainStatuses.find((s) => s.id === "@fuyu/verified-main-probe")?.state, "running");
  assert.equal(mainStatuses.find((s) => s.id === "@fuyu/verified-main-probe")?.tier, "worker");
  assert.equal(mainHost.workerPool.workerCount("official"), 1);
  assert.equal(mainHost.workerPool.workerCount("third-party"), 1);
  assert.equal(mainHost.workerPool.workerCount(), 2);
  assert.equal(mainHost.workerPool.running("@fuyu/official-widget-probe"), true);
  assert.equal(mainHost.workerPool.running("@fuyu/verified-main-probe"), true);

  const callOfficial = (method, params = {}) => mainHost.ctx.clients.call("@fuyu/official-widget-probe", method, params, "desktop");

  assert.deepEqual((await callOfficial("list")).instances, []);
  assert.deepEqual(await callOfficial("add", { widgetId: "card", size: "s" }), { placed: false, reason: "denied" });
  await assert.rejects(() => callOfficial("remove", { instanceId: "todos" }), /cannot remove/);

  bridge.setAutoApprove(true);
  const officialAdded = await callOfficial("add", { widgetId: "card", size: "s" });
  assert.equal(officialAdded.placed, true);
  assert.equal(officialAdded.instance.ownerPlugin, "@fuyu/official-widget-probe");

  const sneakyGet = await restrictedHost.ctx.clients.call("@ann/manual-sneaky", "tryGet", null, "desktop");
  assert.deepEqual(sneakyGet, { ok: false, code: "experimental-required" });

  const peerInvoke = (method, params = {}) =>
    mainHost.serviceHub.invoke("fuyu.desktop-widgets/v1", method, params, { window: PEER_WINDOW, plugin: "@ann/manual-sneaky" });

  assert.deepEqual((await peerInvoke("list")).instances, []);
  await assert.rejects(
    () => peerInvoke("remove", { instanceId: "todos" }),
    (err) => err.code === "forbidden",
  );
  await assert.rejects(
    () => peerInvoke("update", { instanceId: officialAdded.instanceId, hidden: true }),
    (err) => err.code === "forbidden",
  );

  const peerAddDenied = await peerInvoke("add", { widgetId: "card", size: "s" });
  assert.deepEqual(peerAddDenied, { placed: false, reason: "denied" });
  const manualPrompt = bridge.grantPrompts.find((p) => p.pluginId === "@ann/manual-sneaky");
  assert.equal(manualPrompt?.prompt, false);

  bridge.grants.set("@ann/manual-sneaky", true);
  const peerAddGranted = await peerInvoke("add", { widgetId: "card", size: "s" });
  assert.equal(peerAddGranted.placed, true);
  assert.equal((await peerInvoke("list")).instances.length, 1);

  const officialSummary = await mainHost.access("@fuyu/official-widget-probe");
  const officialAccess = officialSummary.kinds.services.find((s) => s.name === "fuyu.desktop-widgets/v1");
  assert.ok(officialAccess?.detail.includes("add"), JSON.stringify(officialSummary));
});
