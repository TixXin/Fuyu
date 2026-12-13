import assert from "node:assert/strict";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { commandsV1 } from "@fuyu/plugin-base/services";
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
      displayName: { "zh-CN": "快捷键示例", en: "Hotkey Demo" },
      description: { "zh-CN": "测试热键权限与条件", en: "Test hotkey flags and conditions" },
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
      return { conflicts: {} };
    },
  };
}

test("commands sync focusIsland, captureSelection and when.app to Rust and refuse runtime captureSelection without selection:read", async () => {
  const rpc = createMockRpc();
  const made = workspace({
    "data/plugins.yml": [
      '- id: "@ann/reader"\n  source: market\n',
      '- id: "@ann/no-sel"\n  source: market\n',
    ].join(""),
    "data/packages/@ann/reader/package.json": manifest("@ann/reader", {
      host: "host.mjs",
      permissions: ["selection:read"],
      commands: [
        {
          id: "capture",
          title: { "zh-CN": "捕获选区", en: "Capture selection" },
          keybinding: "Ctrl+Shift+U",
          focusIsland: true,
          captureSelection: true,
          when: { app: ["Code", "Safari"] },
        },
      ],
    }),
    "data/packages/@ann/reader/icon.svg": "<svg/>",
    "data/packages/@ann/reader/host.mjs": [
      'export const name = "reader";',
      "export function apply(ctx) {",
      '  ctx.commands.register("capture", (args) => args ?? null);',
      "}",
    ].join("\n"),
    "data/packages/@ann/no-sel/package.json": manifest("@ann/no-sel", {
      host: "host.mjs",
      commands: [
        {
          id: "focusOnly",
          title: { "zh-CN": "仅聚岛", en: "Focus only" },
          keybinding: "Ctrl+Shift+J",
          focusIsland: true,
          when: { app: ["Notion"] },
        },
      ],
    }),
    "data/packages/@ann/no-sel/icon.svg": "<svg/>",
    "data/packages/@ann/no-sel/host.mjs": [
      'export const name = "no-sel";',
      "export function apply(ctx) {",
      '  ctx.commands.register("focusOnly", () => "ok");',
      "  globalThis.noSelCommands = ctx.commands;",
      "}",
    ].join("\n"),
  });
  cleanup.push(made.remove);

  const host = await startHost({ dir: join(made.dir, "data"), rpc });
  cleanup.push(() => host.stop());
  await host.settle();

  let commands;
  await host.ctx.plugin({
    name: "reader-caller",
    apply(ctx) {
      commands = ctx.services.get(commandsV1);
    },
  });

  const listed = (await commands.list()).items;
  const capture = listed.find((item) => item.pluginId === "@ann/reader" && item.id === "capture");
  assert.equal(capture?.focusIsland, true);
  assert.equal(capture?.captureSelection, true);
  assert.deepEqual(capture?.when, { app: ["Code", "Safari"] });

  const syncCall = [...rpc.calls].reverse().find((call) => call.method === "pluginKernel.syncHotkeys");
  assert.ok(syncCall, "syncHotkeys was called");
  const syncedCapture = syncCall.params.bindings.find((b) => b.pluginId === "@ann/reader" && b.command === "capture");
  assert.deepEqual(syncedCapture, {
    pluginId: "@ann/reader",
    command: "capture",
    shortcut: "Ctrl+Shift+U",
    focusIsland: true,
    captureSelection: true,
    whenApps: ["Code", "Safari"],
  });

  const syncedFocus = syncCall.params.bindings.find((b) => b.pluginId === "@ann/no-sel" && b.command === "focusOnly");
  assert.deepEqual(syncedFocus, {
    pluginId: "@ann/no-sel",
    command: "focusOnly",
    shortcut: "Ctrl+Shift+J",
    focusIsland: true,
    whenApps: ["Notion"],
  });

  assert.throws(
    () => globalThis.noSelCommands.register("sneaky", () => {}, { captureSelection: true }),
    (err) => err.code === "permission-undeclared",
  );
});
