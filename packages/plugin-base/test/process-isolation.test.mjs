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
  assert.equal(issued.version, "1.0.0", "Rust keeps the count of hung starts per plugin version");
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

test("restricted and isolation: process plugins can inject messages/v1, while restricted-forbidden or main-only dependencies stay waiting with a clear diagnosis", async () => {
  const builtinDir = "builtins";
  const builtinsJson = JSON.stringify({
    format: 1,
    plugins: [
      { id: "messages", kind: "essential", root: "messages", host: "host.mjs", provides: ["messages/v1"] },
      { id: "agents", kind: "essential", root: "agents", host: "host.mjs", provides: ["approvals/v1"] },
    ],
  });
  const messagesHost = [
    'import { defineService } from "@fuyu/plugin-base/services";',
    'const messagesV1 = defineService("messages/v1", { methods: { notify: true }, events: { changed: true } });',
    "export function apply(ctx) {",
    "  const sent = [];",
    "  const handle = ctx.services.provide(messagesV1, {",
    "    notify: (notice, caller) => {",
    "      sent.push({ plugin: caller.plugin ?? null, title: notice?.title ?? '' });",
    "      handle.emit('changed', { count: sent.length });",
    "      return { shown: true, count: sent.length };",
    "    },",
    "  });",
    "}",
  ].join("\n");
  const agentsHost = [
    'import { defineService } from "@fuyu/plugin-base/services";',
    'const approvalsV1 = defineService("approvals/v1", { methods: { list: true }, events: {} });',
    "export function apply(ctx) {",
    "  ctx.provide('search.sources', { register: () => () => {} });",
    "  ctx.services.provide(approvalsV1, { list: () => [] });",
    "}",
  ].join("\n");
  const weatherLike = [
    'import { defineService } from "@fuyu/plugin-base/services";',
    'const messagesV1 = defineService("messages/v1", { methods: { notify: true }, events: { changed: true } });',
    'export const inject = { clients: null, "messages/v1": null };',
    "export function apply(ctx) {",
    "  const messages = ctx.services.get(messagesV1);",
    "  let events = 0;",
    "  messages.on('changed', (e) => { events = e?.count ?? 0; });",
    "  ctx.clients.handle('pingMessages', async () => ({ res: await messages.notify({ title: 'rain' }), events }));",
    "}",
  ].join("\n");
  const space = workspace({
    [`${builtinDir}/builtins.json`]: builtinsJson,
    [`${builtinDir}/messages/host.mjs`]: messagesHost,
    [`${builtinDir}/agents/host.mjs`]: agentsHost,
    "packages/@ann/hand-weather/package.json": JSON.stringify(
      manifestObj("@ann/hand-weather", { host: "host.mjs", client: { settings: "host.mjs" }, inject: { required: ["messages/v1"] } }),
    ),
    "packages/@ann/hand-weather/host.mjs": weatherLike,
    "packages/@ann/hand-approvals/package.json": JSON.stringify(
      manifestObj("@ann/hand-approvals", { host: "host.mjs", inject: { required: ["approvals/v1"] } }),
    ),
    "packages/@ann/hand-approvals/host.mjs": 'export const inject = ["approvals/v1"];\nexport function apply() {}\n',
    "packages/@ann/proc-weather/package.json": JSON.stringify(
      manifestObj("@ann/proc-weather", { host: "host.mjs", isolation: "process", client: { settings: "host.mjs" }, inject: { required: ["messages/v1"] } }),
    ),
    "packages/@ann/proc-weather/host.mjs": weatherLike,
    "packages/@ann/proc-seam/package.json": JSON.stringify(
      manifestObj("@ann/proc-seam", { host: "host.mjs", isolation: "process", inject: { required: ["search.sources"] } }),
    ),
    "packages/@ann/proc-seam/host.mjs": 'export const inject = ["search.sources"];\nexport function apply() {}\n',
    "plugins.yml": config([
      { id: '"@ann/hand-weather"', name: "./hand-weather.mjs", extra: "  source: manual\n" },
      { id: '"@ann/hand-approvals"', name: "./hand-approvals.mjs", extra: "  source: manual\n" },
      { id: '"@ann/proc-weather"', name: "./proc-weather.mjs", extra: "  source: market\n" },
      { id: '"@ann/proc-seam"', name: "./proc-seam.mjs", extra: "  source: market\n" },
    ]),
  });
  cleanup.push(space.remove);

  const main = launch(space.dir, ["--tier", "main", "--builtins", `${space.dir}/${builtinDir}`]);
  const ready = await main.next((m) => m.method === "ready");
  const winCall = await openWindow(ready.params.windows.port, ready.params.windows.token);

  for (const id of ["@ann/hand-weather", "@ann/hand-approvals"]) {
    const peer = await main.call("peer.issue", { plugin: id });
    const sub = launch(space.dir, ["--tier", "restricted", "--plugin", id, "--peer-rpc", "--peer-token", peer.token]);
    sub.onRequest(async (method, params) => {
      if (method === "peer.call") return main.call("peer.rpc", { token: peer.token, method: params?.method, params: params?.params });
      if (method === "peer.net") return main.call("peer.net", { token: peer.token, ...params });
      throw new Error(`unexpected ${method}`);
    });
    main.onNotify((method, params) => {
      if (method === "peer.push" && params?.plugin === id) sub.notify(params.name, params.data, "peer.push");
    });
    await sub.next((m) => m.method === "ready");
  }

  for (const id of ["@ann/proc-weather", "@ann/proc-seam"]) {
    const issued = await main.call("isolated.issue", { plugin: id });
    const sub = launch(space.dir, ["--tier", "process", "--plugin", id, "--peer-rpc", "--peer-token", issued.token]);
    sub.onRequest(async (method, params) => {
      if (method === "isolated.call") return main.call("isolated.rpc", { token: issued.token, method: params?.method, params: params?.params });
      if (method === "isolated.net") return main.call("isolated.net", { token: issued.token, ...params });
      throw new Error(`unexpected ${method}`);
    });
    main.onNotify((method, params) => {
      if (method === "isolated.push" && params?.plugin === id) sub.notify(params.name, params.data, "isolated.push");
    });
    await sub.next((m) => m.method === "ready");
  }

  await eventually(
    async () => {
      const list = await winCall("status");
      return (
        list.find((p) => p.id === "@ann/hand-weather")?.state === "running" &&
        list.find((p) => p.id === "@ann/proc-weather")?.state === "running" &&
        list.find((p) => p.id === "@ann/hand-approvals")?.state === "waiting" &&
        list.find((p) => p.id === "@ann/proc-seam")?.state === "waiting"
      );
    },
    "restricted and isolated weather plugins to reach running while forbidden/unreachable dependencies stay waiting",
  );

  const handPing = await winCall("plugin.call", { plugin: "@ann/hand-weather", method: "pingMessages" });
  assert.equal(handPing.res.shown, true);
  const procPing = await winCall("plugin.call", { plugin: "@ann/proc-weather", method: "pingMessages" });
  assert.equal(procPing.res.shown, true);

  assert.deepEqual((await winCall("diag", { plugin: "@ann/hand-weather" })).problems, []);
  assert.deepEqual((await winCall("diag", { plugin: "@ann/proc-weather" })).problems, []);

  const approvalsDiag = await winCall("diag", { plugin: "@ann/hand-approvals" });
  assert.equal(approvalsDiag.state, "waiting");
  assert.equal(approvalsDiag.problems[0]?.code, "service-restricted");
  assert.equal(approvalsDiag.problems[0]?.service, "approvals/v1");

  const seamDiag = await winCall("diag", { plugin: "@ann/proc-seam" });
  assert.equal(seamDiag.state, "waiting");
  assert.equal(seamDiag.problems[0]?.code, "service-out-of-reach");
  assert.equal(seamDiag.problems[0]?.service, "search.sources");
});
