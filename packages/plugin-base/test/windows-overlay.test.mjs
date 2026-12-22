import assert from "node:assert/strict";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { pluginWindowsV1 } from "@fuyu/plugin-base/services";
import { workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of [...cleanup].reverse()) await step();
});

function manifest(name, app = {}) {
  const owner = name.split("/")[0].slice(1);
  return JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${owner}/plugin`,
    engines: { fuyu: ">=0.5.0" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": "叠层示例", en: "Overlay Demo" },
      description: { "zh-CN": "测试窗口系统属性", en: "Test advanced window properties" },
      icon: "icon.svg",
      categories: ["utilities"],
      ...app,
    },
  });
}

function createMockRpc() {
  const calls = [];
  return {
    calls,
    handle() {},
    async call(method, params) {
      calls.push({ method, params });
      return {};
    },
  };
}

const setRulesFromSettings = (host, params) => host.serviceHub.callFromWindow({ service: "plugin-windows/v1", method: "setRules", params }, "settings");

test("ctx.windows enforces windows:above-fullscreen permission, validates opacity/anchor/interactiveRects, and propagates advanced properties", async () => {
  const rpc = createMockRpc();
  const made = workspace({
    "data/plugins.yml": [
      '- id: "@ann/no-perm"\n  source: market\n',
      '- id: "@ann/full"\n  source: market\n',
    ].join(""),
    "data/packages/@ann/no-perm/package.json": manifest("@ann/no-perm", { host: "host.mjs" }),
    "data/packages/@ann/no-perm/icon.svg": "<svg/>",
    "data/packages/@ann/no-perm/host.mjs": [
      'export const name = "no-perm";',
      "export function apply(ctx) {",
      "  globalThis.noPermWindows = ctx.windows;",
      "}",
    ].join("\n"),
    "data/packages/@ann/full/package.json": manifest("@ann/full", {
      host: "host.mjs",
      permissions: ["windows:above-fullscreen"],
    }),
    "data/packages/@ann/full/icon.svg": "<svg/>",
    "data/packages/@ann/full/host.mjs": [
      'export const name = "full";',
      "export function apply(ctx) {",
      "  globalThis.fullWindows = ctx.windows;",
      "}",
    ].join("\n"),
  });
  cleanup.push(made.remove);

  const host = await startHost({ dir: join(made.dir, "data"), rpc });
  cleanup.push(() => host.stop());
  await host.settle();

  await assert.rejects(
    globalThis.noPermWindows.create({ id: "blocked", aboveFullscreen: true }),
    { code: "permission-undeclared" },
  );
  await assert.rejects(
    globalThis.fullWindows.create({ id: "bad-op", opacity: 0.1 }),
    { code: "bad-params" },
  );
  await assert.rejects(
    globalThis.fullWindows.create({ id: "bad-anchor", anchor: "center" }),
    { code: "bad-params" },
  );
  await assert.rejects(
    globalThis.fullWindows.create({ id: "bad-rect", interactiveRects: [{ x: 0, y: 0, width: -5, height: 10 }] }),
    { code: "bad-params" },
  );

  const rects = [{ x: 4, y: 8, width: 120, height: 32 }];
  const created = await globalThis.fullWindows.create({
    id: "prompter",
    kind: "overlay",
    nonActivating: true,
    aboveFullscreen: true,
    frameless: true,
    contentProtected: true,
    opacity: 0.8,
    displayId: "primary",
    anchor: "cursor",
    interactiveRects: rects,
  });
  assert.equal(created.nonActivating, true);
  assert.equal(created.aboveFullscreen, true);
  assert.equal(created.alwaysOnTop, true);
  assert.equal(created.frameless, true);
  assert.equal(created.contentProtected, true);
  assert.equal(created.opacity, 0.8);
  assert.equal(created.displayId, "primary");
  assert.equal(created.anchor, "cursor");
  assert.deepEqual(created.interactiveRects, rects);

  const openCall = rpc.calls.find((c) => c.method === "pluginKernel.windowOpen" && c.params.spec.windowId === "prompter");
  assert.equal(openCall?.params.spec.aboveFullscreen, true);
  assert.equal(openCall?.params.spec.nonActivating, true);
  assert.equal(openCall?.params.spec.frameless, true);
  assert.equal(openCall?.params.spec.contentProtected, true);
  assert.equal(openCall?.params.spec.opacity, 0.8);
  assert.deepEqual(openCall?.params.spec.interactiveRects, rects);

  const cleared = await globalThis.fullWindows.update("prompter", { interactiveRects: [], opacity: 0.5, frameless: false });
  assert.equal(cleared.interactiveRects, null);
  assert.equal(cleared.opacity, 0.5);
  assert.equal(cleared.frameless, false);
  const updateCall = rpc.calls.find(
    (c) => c.method === "pluginKernel.windowControl" && c.params.action === "update" && c.params.windowId === "prompter",
  );
  assert.deepEqual(updateCall?.params.interactiveRects, []);
  assert.equal(updateCall?.params.opacity, 0.5);
  assert.equal(updateCall?.params.frameless, false);

  let winService;
  await host.ctx.plugin({
    name: "win-guard-check",
    apply(ctx) {
      winService = ctx.services.get(pluginWindowsV1);
    },
  });
  await globalThis.fullWindows.update("prompter", { interactiveRects: rects });
  await setRulesFromSettings(host, { id: "@ann/full", disallowAlwaysOnTop: true, disallowClickThrough: true });
  const [guarded] = (await winService.list({ id: "@ann/full" })).items;
  assert.equal(guarded.aboveFullscreen, false);
  assert.equal(guarded.alwaysOnTop, false);
  assert.equal(guarded.interactiveRects, null);
});
