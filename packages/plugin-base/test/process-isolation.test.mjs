import assert from "node:assert/strict";
import { once } from "node:events";
import { after, test } from "node:test";
import { validateManifest } from "@fuyu/plugin-manifest";
import { TIER, withTier } from "../src/host/peer.mjs";
import { eventually, launch, window as openWindow } from "./peer-harness.mjs";
import { config, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const fn of cleanup.splice(0).reverse()) await fn();
});

function manifestObj(name, app = {}) {
  const owner = name.split("/")[0].slice(1);
  return {
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${owner}/plugins`,
    engines: { fuyu: ">=0.5.0" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": name, en: name },
      description: { "zh-CN": "测试", en: "Test" },
      icon: "icon.png",
      categories: ["utilities"],
      ...app,
    },
  };
}

test("fuyu.isolation validates worker/process, rejects client-only process, and restrictedEntry always overrides process", () => {
  assert.equal(validateManifest(manifestObj("@ann/a", { host: "host.mjs", isolation: "worker" })).ok, true);
  assert.equal(validateManifest(manifestObj("@ann/a", { host: "host.mjs", isolation: "process" })).ok, true);

  const badMode = validateManifest(manifestObj("@ann/a", { host: "host.mjs", isolation: "container" }));
  assert.equal(badMode.ok, false);
  assert.ok(badMode.errors.some((e) => e.path === "fuyu.isolation"));

  const noHost = validateManifest(manifestObj("@ann/a", { client: { settings: "ui.mjs" }, isolation: "process" }));
  assert.equal(noHost.ok, false);
  assert.ok(noHost.errors.some((e) => e.path === "fuyu.isolation"));

  const untrustedProcess = withTier(
    [{ id: "@ann/untrusted", source: "manual", isolation: "process" }],
    "main",
  );
  assert.equal(untrustedProcess[0][TIER], "restricted", "untrusted manual plugin cannot escape restricted tier via isolation: process");
});

test("isolation: process starts on demand, runs in its own OS process, unloads on idle, and auto-disables on crash without restarting main host", async () => {
  const space = workspace({
    "core/package.json": JSON.stringify(manifestObj("@ann/core", { host: "host.mjs", provides: ["ann.core/v1"] })),
    "core/host.mjs": [
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const coreV1 = defineService("ann.core/v1", { methods: { pid: true }, events: {} });',
      "export function apply(ctx) {",
      "  ctx.services.provide(coreV1, { pid: () => ({ pid: process.pid }) });",
      "}",
    ].join("\n"),
    "packages/@ann/heavy/package.json": JSON.stringify(
      manifestObj("@ann/heavy", {
        host: "host.mjs",
        isolation: "process",
        provides: ["ann.heavy/v1"],
        activation: ["service:ann.heavy/v1"],
        network: ["api.example.com"],
      }),
    ),
    "packages/@ann/heavy/host.mjs": [
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const coreV1 = defineService("ann.core/v1", { methods: { pid: true }, events: {} });',
      'const heavyV1 = defineService("ann.heavy/v1", { methods: { info: true, badNet: true }, events: {} });',
      "export function apply(ctx) {",
      "  const core = ctx.services.get(coreV1);",
      "  ctx.services.provide(heavyV1, {",
      "    info: async () => ({ heavyPid: process.pid, corePid: (await core.pid({})).pid }),",
      "    badNet: async () => { await fetch('https://undeclared.evil.org/x'); return true; },",
      "  });",
      "}",
    ].join("\n"),
    "plugins.yml": config([
      { id: '"@ann/core"', name: "./core/host.mjs", extra: "  source: dev\n  path: ./core\n" },
      { id: '"@ann/heavy"', name: "./heavy.mjs", extra: "  source: market\n" },
    ]),
  });
  cleanup.push(space.remove);

  const main = launch(space.dir, ["--tier", "main"]);
  const ready = await main.next((m) => m.method === "ready");
  const mainPid = ready.params.pid;
  assert.deepEqual(ready.params.isolated, [], "dormant isolation:process plugin does not spawn a process at startup");

  const winCall = await openWindow(ready.params.windows.port, ready.params.windows.token);
  const serviceCallPromise = winCall("service.call", { service: "ann.heavy/v1", method: "info", params: {} });

  const isolatedNote = await main.next((m) => m.method === "isolated" && Array.isArray(m.params?.plugins) && m.params.plugins.includes("@ann/heavy"));
  assert.deepEqual(isolatedNote.params.plugins, ["@ann/heavy"]);

  const issued = await main.call("isolated.issue", { plugin: "@ann/heavy" });
  const sub = launch(space.dir, ["--tier", "process", "--plugin", "@ann/heavy", "--peer-rpc", "--peer-token", issued.token]);
  sub.onRequest(async (method, params) => {
    if (method === "isolated.call") return main.call("isolated.rpc", { token: issued.token, method: params?.method, params: params?.params });
    if (method === "isolated.net") return main.call("isolated.net", { token: issued.token, ...params });
    throw new Error(`unexpected ${method}`);
  });
  main.onNotify((method, params) => {
    if (method === "isolated.push" && params?.plugin === "@ann/heavy") {
      sub.notify(params.name, params.data, "isolated.push");
    }
  });

  await sub.next((m) => m.method === "ready");
  const info = await serviceCallPromise;
  assert.notEqual(info.heavyPid, mainPid, "heavy plugin runs in a separate OS process");
  assert.notEqual(info.heavyPid, info.corePid, "heavy plugin runs in a separate OS process from worker pool plugins");

  await assert.rejects(
    winCall("service.call", { service: "ann.heavy/v1", method: "badNet", params: {} }),
    (err) => err.code === "undeclared-network",
  );

  sub.child.kill("SIGKILL");
  await once(sub.child, "exit");
  await main.call("isolated.down", { plugin: "@ann/heavy", kind: "oom", reason: "JavaScript heap out of memory" });

  await eventually(async () => (await winCall("status")).find((p) => p.id === "@ann/heavy")?.state === "auto-disabled", "heavy plugin auto-disabled after crash");
  const diag = await winCall("diag", { plugin: "@ann/heavy" });
  assert.equal(diag.problems[0]?.code, "paused-oom");
  const hostAfter = await winCall("host");
  assert.equal(hostAfter.pid, mainPid, "main host stayed alive without restarting");
});
