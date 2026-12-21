import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { layerOf, startHost } from "@fuyu/plugin-base/host";
import { SOURCE, isFoundationLayer, layerOfOptions } from "../../../src/desktop/ui/features/plugin-kernel/host/callerLayer.mjs";
import { normalizeSettingsCasParams } from "../../../src/desktop/ui/features/plugin-kernel/host/settingsKvHost.mjs";
import {
  BUILTINS,
  RETINA_DISPLAY,
  createMockDesktopRust,
  pluginManifest,
  until,
  writeJson,
} from "../timer/desktop-widgets-service-harness.mjs";

const cleanup = [];
after(async () => {
  for (const step of cleanup.splice(0).reverse()) await step();
});

function makeTempDir(prefix) {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  return dir;
}

test("third-party plugins declaring privileged permissions are still rejected by settings.kv/v1 and privileged desktop.canvas/v1 methods, and displays() requires system:read", async () => {
  assert.throws(
    () =>
      normalizeSettingsCasParams({
        key: "fuyu-desktop-widgets",
        before: null,
        after: "x".repeat(256 * 1024 + 1),
      }),
    { code: "too-large" },
  );

  const root = makeTempDir("kernel-hardening-");
  const mock = createMockDesktopRust();
  let rustEventEmit = null;
  const baseHandle = mock.rpc.handle.bind(mock.rpc);
  mock.rpc.handle = (method, fn) => {
    if (method === "event") rustEventEmit = fn;
    return baseHandle(method, fn);
  };
  const mediaCalls = [];
  let nextPickResponse = () => ({ requestId: 42 });
  const baseCall = mock.rpc.call.bind(mock.rpc);
  mock.rpc.call = async (method, params) => {
    if (method === "desktopWidgets.pickMedia") {
      mediaCalls.push({ method, params });
      return nextPickResponse(params);
    }
    if (method === "desktopWidgets.listMedia") {
      mediaCalls.push({ method, params });
      return {
        grantId: params.grantId,
        mode: "file",
        label: "bg.png",
        count: 1,
        paths: [`/desktop-media/${params.grantId}/0`],
      };
    }
    if (method === "desktopWidgets.removeMedia") {
      mediaCalls.push({ method, params });
      return true;
    }
    return baseCall(method, params);
  };

  const dataDir = join(root, "data");
  const servicesUrl = import.meta.resolve("@fuyu/plugin-services");

  writeJson(
    join(dataDir, "packages/@ann/wannabe"),
    "package.json",
    pluginManifest("@ann/wannabe", {
      slots: [],
      withClient: false,
      desktopWidgets: null,
      experimental: [],
      permissions: [
        "desktop:bounds",
        "desktop:layout",
        "desktop:media",
        "settings:desktop-widgets",
        "system:read",
      ],
    }),
  );
  writeJson(join(dataDir, "packages/@ann/wannabe"), "icon.svg", "<svg/>");
  writeJson(
    join(dataDir, "packages/@ann/wannabe"),
    "host.mjs",
    `import { desktopCanvasV1, settingsKvV1 } from ${JSON.stringify(servicesUrl)};
export const inject = ["clients", "desktop.canvas/v1", "settings.kv/v1"];
export function apply(ctx) {
  const canvas = ctx.services.get(desktopCanvasV1);
  const kv = ctx.services.get(settingsKvV1);
  const grantEvents = [];
  canvas.on("grantDecision", (ev) => grantEvents.push(ev));
  ctx.clients.handle("kvGet", (p) => kv.get(p));
  ctx.clients.handle("kvCas", (p) => kv.cas(p));
  ctx.clients.handle("kvSub", () => { kv.on("changed", () => {}); return true; });
  ctx.clients.handle("displays", () => canvas.displays());
  ctx.clients.handle("state", () => canvas.state());
  ctx.clients.handle("syncOwned", (p) => canvas.syncOwnedWidgets(p));
  ctx.clients.handle("grantStatus", (p) => canvas.grantStatus(p));
  ctx.clients.handle("ensureAddGrant", (p) => canvas.ensureAddGrant(p));
  ctx.clients.handle("pickMedia", (p) => canvas.pickMedia(p));
  ctx.clients.handle("listMedia", (p) => canvas.listMedia(p));
  ctx.clients.handle("removeMedia", (p) => canvas.removeMedia(p));
  ctx.clients.handle("grantEvents", () => [...grantEvents]);
}
`,
  );

  writeJson(
    join(dataDir, "packages/@ann/bounds-only"),
    "package.json",
    pluginManifest("@ann/bounds-only", {
      slots: [],
      withClient: false,
      desktopWidgets: null,
      experimental: [],
      permissions: ["desktop:bounds"],
    }),
  );
  writeJson(join(dataDir, "packages/@ann/bounds-only"), "icon.svg", "<svg/>");
  writeJson(
    join(dataDir, "packages/@ann/bounds-only"),
    "host.mjs",
    `import { desktopCanvasV1 } from ${JSON.stringify(servicesUrl)};
export const inject = ["clients", "desktop.canvas/v1"];
export function apply(ctx) {
  const canvas = ctx.services.get(desktopCanvasV1);
  ctx.clients.handle("displays", () => canvas.displays());
  ctx.clients.handle("grantStatus", () => canvas.grantStatus());
}
`,
  );

  writeJson(
    dataDir,
    "plugins.yml",
    [
      '- id: "@ann/wannabe"\n  source: market\n',
      '- id: "@ann/bounds-only"\n  source: market\n',
    ].join(""),
  );

  const host = await startHost({
    dir: dataDir,
    builtins: BUILTINS,
    rpc: mock.rpc,
    locale: "zh-CN",
    enableWorkerPool: false,
    memorySampling: false,
  });
  cleanup.push(() => host.stop());
  await host.settle();

  await assert.rejects(
    () => host.ctx.clients.call("@ann/wannabe", "kvGet", { key: "fuyu-desktop-widgets" }, "island"),
    { code: "forbidden" },
  );
  await assert.rejects(
    () =>
      host.ctx.clients.call(
        "@ann/wannabe",
        "kvCas",
        { key: "fuyu-desktop-widgets", before: null, after: '{"enabled":true,"widgets":[]}' },
        "island",
      ),
    { code: "forbidden" },
  );
  await assert.rejects(
    () => host.ctx.clients.call("@ann/wannabe", "kvSub", {}, "island"),
    { code: "forbidden" },
  );

  await assert.rejects(
    () => host.ctx.clients.call("@ann/wannabe", "state", {}, "island"),
    { code: "forbidden" },
  );
  await assert.rejects(
    () => host.ctx.clients.call("@ann/wannabe", "syncOwned", { ownedWidgets: {} }, "island"),
    { code: "forbidden" },
  );
  await assert.rejects(
    () =>
      host.ctx.clients.call(
        "@ann/wannabe",
        "ensureAddGrant",
        { pluginId: "@ann/victim", prompt: true },
        "island",
      ),
    { code: "forbidden" },
  );
  await assert.rejects(
    () => host.ctx.clients.call("@ann/wannabe", "grantStatus", { pluginId: "@ann/victim" }, "island"),
    { code: "forbidden" },
  );

  const selfStatus = await host.ctx.clients.call("@ann/wannabe", "grantStatus", {}, "island");
  assert.equal(selfStatus.granted, false);
  const selfEnsure = await host.ctx.clients.call(
    "@ann/wannabe",
    "ensureAddGrant",
    { pluginId: "@ann/wannabe", prompt: false },
    "island",
  );
  assert.equal(selfEnsure.granted, false);

  rustEventEmit?.({
    name: "desktopWidgets.grantDecision",
    data: { pluginId: "@ann/victim", requestId: 9, granted: true },
  });
  rustEventEmit?.({
    name: "desktopWidgets.grantDecision",
    data: { pluginId: "@ann/wannabe", requestId: 10, granted: true },
  });
  assert.ok(
    await until(async () => {
      const evs = await host.ctx.clients.call("@ann/wannabe", "grantEvents", {}, "island");
      return evs.some((ev) => ev.pluginId === "@ann/wannabe");
    }),
  );
  const received = await host.ctx.clients.call("@ann/wannabe", "grantEvents", {}, "island");
  assert.equal(
    received.some((ev) => ev.pluginId === "@ann/victim"),
    false,
    "third-party subscriber must not receive grantDecision for other plugins",
  );

  await assert.rejects(
    () => host.ctx.clients.call("@ann/bounds-only", "displays", {}, "island"),
    { code: "permission-undeclared" },
  );
  const displays = await host.ctx.clients.call("@ann/wannabe", "displays", {}, "island");
  assert.equal(displays.displays[0].monitorKey, RETINA_DISPLAY.monitorKey);

  const pickPromise = host.ctx.clients.call("@ann/wannabe", "pickMedia", { mode: "file" }, "island");
  assert.ok(await until(() => mediaCalls.some((c) => c.method === "desktopWidgets.pickMedia")));
  rustEventEmit?.({
    name: "desktopWidgets.mediaPicked",
    data: {
      requestId: 42,
      pluginId: "@ann/wannabe",
      status: "ok",
      grant: {
        grantId: "0123456789abcdef",
        mode: "file",
        label: "bg.png",
        count: 1,
        paths: ["/desktop-media/0123456789abcdef/0"],
      },
    },
  });
  const picked = await pickPromise;
  assert.equal(picked?.grantId, "0123456789abcdef");

  await host.ctx.clients.call("@ann/wannabe", "listMedia", { grantId: "0123456789abcdef" }, "island");
  await host.ctx.clients.call("@ann/wannabe", "removeMedia", { grantId: "0123456789abcdef" }, "island");
  const listCall = mediaCalls.find((c) => c.method === "desktopWidgets.listMedia");
  const removeCall = mediaCalls.find((c) => c.method === "desktopWidgets.removeMedia");
  assert.equal(listCall?.params?.pluginId, "@ann/wannabe");
  assert.equal(listCall?.params?.isFoundation, false);
  assert.equal(removeCall?.params?.pluginId, "@ann/wannabe");
  assert.equal(removeCall?.params?.isFoundation, false);

  nextPickResponse = () => ({ requestId: 43 });
  const cancelPromise = host.ctx.clients.call("@ann/wannabe", "pickMedia", { mode: "folder" }, "island");
  assert.ok(await until(() => mediaCalls.filter((c) => c.method === "desktopWidgets.pickMedia").length >= 2));
  rustEventEmit?.({
    name: "desktopWidgets.mediaPicked",
    data: { requestId: 43, pluginId: "@ann/wannabe", status: "cancelled" },
  });
  assert.equal(await cancelPromise, null);

  nextPickResponse = () => ({ requestId: 44 });
  const timeoutPromise = host.ctx.clients.call("@ann/wannabe", "pickMedia", { mode: "file" }, "island");
  assert.ok(await until(() => mediaCalls.filter((c) => c.method === "desktopWidgets.pickMedia").length >= 3));
  rustEventEmit?.({
    name: "desktopWidgets.mediaPicked",
    data: { requestId: 44, pluginId: "@ann/wannabe", status: "timeout", error: "timed out" },
  });
  await assert.rejects(() => timeoutPromise, { code: "timeout" });

  nextPickResponse = () => {
    throw Object.assign(new Error("busy"), { code: "pending" });
  };
  await assert.rejects(
    () => host.ctx.clients.call("@ann/wannabe", "pickMedia", { mode: "file" }, "island"),
    { code: "pending" },
  );
});

test("callerLayer matches plugin-base layerOf and allows verified foundation packages while rejecting spoofs", () => {
  const cases = [
    { id: "plugin-kernel", kind: "essential" },
    { id: "desktop-widgets", kind: "builtin", layer: "foundation" },
    { id: "todos", kind: "builtin" },
    { id: "@fuyu/base-desktop-widgets", source: "market", official: true },
    { id: "@fuyu/weather", source: "market", official: true },
    { id: "@fuyu/base-desktop-widgets", source: "dev", official: true },
    { id: "@fuyu/base-desktop-widgets", source: "manual", verified: true, official: true },
    { id: "@fuyu/base-desktop-widgets", source: "manual", verified: false, official: true },
    { id: "@fuyu/base-desktop-widgets", source: "market", official: true, unreviewed: true },
    { id: "@ann/third-party", source: "market" },
    { id: "spoof", kind: "foundation" },
    {
      id: "@fuyu/base-desktop-widgets",
      source: "market",
      [SOURCE]: { source: "market", official: true, package: "@fuyu/base-desktop-widgets" },
    },
    {
      id: "@fuyu/base-desktop-widgets",
      source: "market",
      [SOURCE]: { source: "market", official: true, package: "@fuyu/other" },
    },
  ];
  for (const opt of cases) {
    assert.equal(layerOfOptions(opt), layerOf(opt), JSON.stringify(opt));
  }
  assert.equal(isFoundationLayer({ id: "plugin-kernel", kind: "essential" }), true);
  assert.equal(isFoundationLayer({ id: "desktop-widgets", kind: "builtin", layer: "foundation" }), true);
  assert.equal(isFoundationLayer({ id: "@fuyu/base-desktop-widgets", source: "market", official: true }), true);
  assert.equal(isFoundationLayer({ id: "@fuyu/weather", source: "market", official: true }), false);
  assert.equal(isFoundationLayer({ id: "@fuyu/base-desktop-widgets", source: "dev", official: true }), false);
  assert.equal(isFoundationLayer({ id: "@ann/third-party", source: "market" }), false);
});
