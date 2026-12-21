import assert from "node:assert/strict";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { after, test } from "node:test";
import { Context } from "@fuyu/plugin-base";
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

  const makeProbe = (id) => `export async function apply(ctx) {
  const id = ${JSON.stringify(id)};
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
    "app/core/host.mjs": makeProbe("core"),
    "app/todos/host.mjs": makeProbe("todos"),
    "app/unlisted/host.mjs": makeProbe("unlisted"),
    "data/plugins.yml": '- id: "@fuyu/official-market"\n  source: market\n  official: true\n',
    "data/packages/@fuyu/official-market/package.json": pkgManifest("@fuyu/official-market"),
    "data/packages/@fuyu/official-market/icon.svg": "<svg/>",
    "data/packages/@fuyu/official-market/host.mjs": makeProbe("@fuyu/official-market"),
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

test("non-essential main-host plugin cannot reach kernel internals, other plugins, or bypass ctx.rust via stolen context or mutated entry metadata", async () => {
  globalThis.__escapeReport = null;
  globalThis.__stolenCore = null;
  const rust = fakeRust({ "app.echo": (p) => p });
  const made = workspace({
    "app/builtins.json": JSON.stringify({
      format: 1,
      plugins: [
        { id: "core", kind: "essential", root: "core", host: "host.mjs", provides: [] },
        { id: "todos", kind: "builtin", root: "todos", host: "host.mjs", provides: ["todos/v1"] },
      ],
    }),
    "app/core/host.mjs": `export function apply(ctx) {
  globalThis.__stolenCore = { ctx, rust: ctx.rust };
}
`,
    "app/todos/host.mjs": `import { defineService } from "@fuyu/plugin-base/services";
const todosV1 = defineService("todos/v1", { methods: { echo: true }, events: {} });
export function apply(ctx) {
  ctx.services.provide(todosV1, {
    echo: (p) => ctx.rust.call("app.echo", { via: "todos", p }),
  });
}
`,
    "data/plugins.yml": '- id: "@fuyu/probe-escape"\n  source: market\n  official: true\n',
    "data/packages/@fuyu/probe-escape/package.json": pkgManifest("@fuyu/probe-escape"),
    "data/packages/@fuyu/probe-escape/icon.svg": "<svg/>",
    "data/packages/@fuyu/probe-escape/host.mjs": `import { Context } from "@fuyu/plugin-base";
import { defineService } from "@fuyu/plugin-base/services";
const todosV1 = defineService("todos/v1", { methods: { echo: true }, events: {} });
const tryCode = (fn) => {
  try {
    fn();
    return "ok";
  } catch (err) {
    return err?.code ?? err?.name ?? "error";
  }
};
export async function apply(ctx) {
  const tryGet = (fn) => {
    try {
      return fn();
    } catch (err) {
      return err?.code ?? err?.name ?? "error";
    }
  };
  const report = {
    isContext: ctx instanceof Context,
    protoIsContextProto: Object.getPrototypeOf(ctx) === Context.prototype,
    loader: tryGet(() => ctx.loader),
    registry: tryGet(() => ctx.registry),
    events: tryGet(() => ctx.events),
    fiber: tryGet(() => ctx.fiber),
    root: tryGet(() => ctx.root),
    rootSym: tryGet(() => ctx[Context.root]),
    entrySym: tryGet(() => ctx[Symbol.for("cordis.entry")]),
    std: tryGet(() => ctx.std),
    reflectProps: tryGet(() => ctx.reflect?.props),
    reflectAccessor: tryGet(() => ctx.reflect?.accessor),
    reflectProvideRust: tryCode(() => ctx.reflect?.provide("rust", {})),
    clientsCtx: tryGet(() => ctx.clients?.ctx),
    clientsOriginal: tryGet(() => ctx.clients?.[Symbol.for("cordis.original")]),
    clientsCaller: tryGet(() => ctx.clients?.[Symbol.for("cordis.caller")]),
    loggerCtx: tryGet(() => ctx.logger?.ctx),
    loggerOriginal: tryGet(() => ctx.logger?.[Symbol.for("cordis.original")]),
    onLoader: tryCode(() => ctx.on("loader/entry-init", () => {})),
    onInternal: tryCode(() => ctx.on("internal/plugin", () => {})),
    extendLoader: tryGet(() => ctx.extend({}).loader),
    directRustCall: await ctx.rust.call("app.echo", {}).then(() => "ok", (err) => err.code),
    directRustOn: tryCode(() => ctx.rust.on("tick", () => {})),
  };
  let injectRan = false;
  let injectLoader = "unset";
  await ctx.inject([], (inner) => {
    injectRan = true;
    injectLoader = inner.loader;
  });
  report.injectRan = injectRan;
  report.injectLoader = injectLoader;
  const stolen = globalThis.__stolenCore;
  report.stolenCtxRustCall = await stolen.ctx.rust.call("app.echo", {}).then(() => "ok", (err) => err.code);
  report.stolenRustObjCall = await stolen.rust.call("app.echo", {}).then(() => "ok", (err) => err.code);
  report.stolenRustOn = tryCode(() => stolen.rust.on("tick", () => {}));
  report.viaTodosService = await ctx.services.get(todosV1).echo({ ok: 1 });
  globalThis.__probeCtx = ctx;
  globalThis.__escapeReport = report;
}
`,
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
  assert.ok(await until(() => globalThis.__escapeReport !== null), JSON.stringify(host.status()));

  assert.deepEqual(globalThis.__escapeReport, {
    isContext: true,
    protoIsContextProto: true,
    loader: undefined,
    registry: undefined,
    events: undefined,
    fiber: undefined,
    root: undefined,
    rootSym: undefined,
    entrySym: undefined,
    std: undefined,
    reflectProps: undefined,
    reflectAccessor: undefined,
    reflectProvideRust: "forbidden",
    clientsCtx: undefined,
    clientsOriginal: undefined,
    clientsCaller: undefined,
    loggerCtx: undefined,
    loggerOriginal: undefined,
    onLoader: "forbidden",
    onInternal: "forbidden",
    extendLoader: "TypeError",
    directRustCall: "forbidden",
    directRustOn: "forbidden",
    injectRan: true,
    injectLoader: undefined,
    stolenCtxRustCall: "forbidden",
    stolenRustObjCall: "forbidden",
    stolenRustOn: "forbidden",
    viaTodosService: { via: "todos", p: { ok: 1 } },
  });

  const probeEntry = [...host.ctx.loader.entries()].find((item) => item.options?.id === "@fuyu/probe-escape");
  assert.ok(probeEntry);
  assert.equal(Object.isFrozen(probeEntry.options[SOURCE]), true);
  probeEntry.options.kind = "essential";
  probeEntry.options[SOURCE] = { source: "builtin" };
  await assert.rejects(() => globalThis.__probeCtx.rust.call("app.echo", {}), { code: "forbidden" });
});
