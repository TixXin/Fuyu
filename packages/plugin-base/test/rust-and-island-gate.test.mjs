import assert from "node:assert/strict";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { after, test } from "node:test";
import { LEGACY_BUILTIN_RUST_CALLERS, isRustCallerAllowed, startHost } from "@fuyu/plugin-base/host";
import { connect } from "../src/host/rpc.mjs";
import { SOURCE } from "../src/host/sources-key.mjs";
import { until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of cleanup.splice(0).reverse()) await step();
});

function fakeRust(methods = {}) {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    if (message.id === undefined) return;
    const fn = methods[message.method];
    if (!fn) return write({ id: message.id, error: { code: "no-method", message: `no ${message.method}` } });
    try {
      write({ id: message.id, result: await fn(message.params) });
    } catch (error) {
      write({ id: message.id, error: { code: error.code ?? "failed", message: error.message } });
    }
  });
  return {
    rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }),
    emit: (name, data) => write({ method: "event", params: { name, data } }),
  };
}

function pkgManifest(name, app = {}) {
  const scope = name.split("/")[0].slice(1);
  const owner = scope === "fuyu" ? "TixXin" : scope;
  return JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${owner}/plugins`,
    engines: { fuyu: ">=0.3.18" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": name, en: name },
      description: { "zh-CN": "测试", en: "Test" },
      icon: "icon.svg",
      categories: ["utilities"],
      host: "host.mjs",
      ...app,
    },
  });
}

test("ctx.rust rejects non-essential callers unless listed in the legacy built-in transition allowlist, and blocks spoofing from market or dev", async () => {
  const allow = new Set(["legacy-ok"]);
  assert.equal(isRustCallerAllowed({ options: { id: "core", kind: "essential", [SOURCE]: { source: "builtin" } } }, allow), true);
  assert.equal(isRustCallerAllowed({ options: { id: "legacy-ok", kind: "builtin", [SOURCE]: { source: "builtin" } } }, allow), true);
  assert.equal(isRustCallerAllowed({ options: { id: "search", kind: "builtin", [SOURCE]: { source: "builtin" } } }, allow), false);
  assert.equal(isRustCallerAllowed({ options: { id: "legacy-ok", kind: "third-party", [SOURCE]: { source: "dev" } } }, allow), false);
  assert.equal(isRustCallerAllowed({ options: { id: "@fuyu/todos", kind: "third-party", [SOURCE]: { source: "market", official: true } } }, allow), false);
  assert.ok(Array.isArray(LEGACY_BUILTIN_RUST_CALLERS) && !LEGACY_BUILTIN_RUST_CALLERS.includes("search"));

  const probe = `export async function apply(ctx) {
  const id = ctx.fiber.parent?.[Symbol.for("cordis.entry")]?.options?.id;
  const callRes = await ctx.rust.call("app.echo", { id }).then(() => "ok", (err) => err.code);
  let onRes = "ok";
  try {
    ctx.rust.on("tick", () => {});
  } catch (err) {
    onRes = err.code;
  }
  globalThis.__rustGate[id] = { call: callRes, on: onRes };
}
`;
  globalThis.__rustGate = {};
  const rust = fakeRust({ "app.echo": (p) => p });
  const made = workspace({
    "app/builtins.json": JSON.stringify({
      format: 1,
      plugins: [
        { id: "core", kind: "essential", root: "core", host: "host.mjs", provides: [] },
        { id: "todos", kind: "builtin", root: "todos", host: "host.mjs", provides: [] },
        { id: "unlisted", kind: "builtin", root: "unlisted", host: "host.mjs", provides: [] },
      ],
    }),
    "app/core/host.mjs": probe,
    "app/todos/host.mjs": probe,
    "app/unlisted/host.mjs": probe,
    "data/plugins.yml": '- id: "@fuyu/official-market"\n  source: market\n  official: true\n',
    "data/packages/@fuyu/official-market/package.json": pkgManifest("@fuyu/official-market"),
    "data/packages/@fuyu/official-market/icon.svg": "<svg/>",
    "data/packages/@fuyu/official-market/host.mjs": probe,
  });
  cleanup.push(made.remove);

  const host = await startHost({
    dir: join(made.dir, "data"),
    builtins: join(made.dir, "app"),
    rpc: rust.rpc,
    rustAllowlist: ["todos"],
    enableWorkerPool: false,
    memorySampling: false,
  });
  cleanup.push(() => host.stop());
  await host.settle();
  assert.ok(await until(() => Object.keys(globalThis.__rustGate).length === 4), JSON.stringify(host.status()));

  assert.deepEqual(globalThis.__rustGate, {
    core: { call: "ok", on: "ok" },
    todos: { call: "ok", on: "ok" },
    unlisted: { call: "forbidden", on: "forbidden" },
    "@fuyu/official-market": { call: "forbidden", on: "forbidden" },
  });
});

test("ctx.island restricts legacy notice methods, scopes isListening to service providers, and records ctx.island and ctx.windows access", async () => {
  const made = workspace({
    "app/builtins.json": JSON.stringify({
      format: 1,
      plugins: [
        { id: "plain-builtin", kind: "builtin", root: "plain", host: "host.mjs", provides: [] },
      ],
    }),
    "app/plain/host.mjs": `export const inject = ["island"];
export function apply(ctx) {
  globalThis.__plainIsland = ctx.island;
}
`,
    "data/plugins.yml": '- id: "@fuyu/base-search"\n  source: market\n  official: true\n',
    "data/packages/@fuyu/base-search/package.json": pkgManifest("@fuyu/base-search", {
      replaces: ["search/v1"],
      inject: { required: ["island", "windows"] },
    }),
    "data/packages/@fuyu/base-search/icon.svg": "<svg/>",
    "data/packages/@fuyu/base-search/host.mjs": `import { defineService } from "@fuyu/plugin-base/services";
const searchV1 = defineService("search/v1", { methods: { open: true }, events: { open: true } });
export const inject = ["island", "windows"];
export function apply(ctx) {
  ctx.services.provide(searchV1, { open: () => ({ opened: true }) });
  globalThis.__searchIsland = ctx.island;
  globalThis.__searchWindows = ctx.windows;
}
`,
  });
  cleanup.push(made.remove);

  const host = await startHost({
    dir: join(made.dir, "data"),
    builtins: join(made.dir, "app"),
    enableWorkerPool: false,
    memorySampling: false,
  });
  cleanup.push(() => host.stop());
  await host.settle();

  assert.equal(globalThis.__plainIsland.notify, undefined);
  assert.equal(globalThis.__plainIsland.offer, undefined);
  assert.equal(globalThis.__plainIsland.onNoticeAction, undefined);
  assert.equal(typeof globalThis.__searchIsland.isListening, "function");

  const detachIsland = host.islandControl.attachWindows({
    connected: () => ["island"],
    publish: (name, payload) => {
      if (name === "island.request") host.islandControl.settle({ id: payload.id, value: true }, "island");
    },
  });
  cleanup.push(detachIsland);
  host.serviceHub.windowCall("service.on", { service: "search/v1", event: "open" }, "island");
  host.serviceHub.windowCall("service.on", { service: "todos/v1", event: "changed" }, "island");

  assert.equal(globalThis.__searchIsland.isListening("search/v1", "open"), true);
  assert.equal(globalThis.__searchIsland.isListening("todos/v1", "changed"), false);

  await globalThis.__searchIsland.openBuiltin("search");
  await globalThis.__searchWindows.create({ id: "panel", title: "Search", width: 320, height: 240 });

  const access = await host.access("@fuyu/base-search");
  const recordedServices = Object.fromEntries(access.kinds.services.map((item) => [item.name, item.detail]));
  assert.ok(recordedServices["ctx.island"]?.includes("openBuiltin"), JSON.stringify(recordedServices));
  assert.ok(recordedServices["plugin-windows/v1"]?.includes("create"), JSON.stringify(recordedServices));
});
