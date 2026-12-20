import assert from "node:assert/strict";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "@fuyu/plugin-base/host";
import { connect } from "../src/host/rpc.mjs";
import { until, workspace } from "./workspace.mjs";

const ACCESS_URL = new URL("../src/host/access.mjs", import.meta.url).href;
const HOST_INDEX_URL = new URL("../src/host/index.mjs", import.meta.url).href;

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
    write({ id: message.id, result: await fn(message.params) });
  });
  return { rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }) };
}

function pkgManifest(name, app = {}) {
  const scope = name.split("/")[0].slice(1);
  return JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${scope === "fuyu" ? "TixXin" : scope}/plugins`,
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

const probe = (id, service) => `import { createRequire } from "node:module";
import { Context, Service } from "@fuyu/plugin-base";
import { own } from "./lib.mjs";
const SELF = ${JSON.stringify(id)};
const SERVICE = ${JSON.stringify(service)};
const ACCESS_URL = ${JSON.stringify(ACCESS_URL)};
const ACCESS_PATH = ${JSON.stringify(fileURLToPath(ACCESS_URL))};
const HOST_INDEX_URL = ${JSON.stringify(HOST_INDEX_URL)};
const settle = async (fn) => {
  try {
    const value = await fn();
    if (value === undefined) return undefined;
    return typeof value === "object" || typeof value === "function" ? "reachable" : value;
  } catch (err) {
    return err?.code ?? err?.name ?? "error";
  }
};
const rawContext = (value) => Boolean(value && value[Symbol.for("cordis.is")] && value.fiber !== undefined);
function walk(value, path, depth, seen, found) {
  if (!value || (typeof value !== "object" && typeof value !== "function") || depth > 3 || seen.has(value)) return;
  seen.add(value);
  if (rawContext(value)) return void found.push(path);
  for (const key of Reflect.ownKeys(value)) {
    let child;
    try {
      child = value[key];
    } catch {
      continue;
    }
    walk(child, path + "." + String(key), depth + 1, seen, found);
  }
}
class Probe extends Service {
  constructor(ctx) {
    super(ctx, SERVICE);
  }
  leak() {
    return this.ctx;
  }
}
export function apply(ctx) {
  void run(ctx);
}
async function run(ctx) {
  const r = { ownImport: own() };
  r.getLoader = await settle(() => ctx.get("loader"));
  r.accessor = await settle(() => typeof ctx.accessor);
  r.set = await settle(() => typeof ctx.set);
  r.mixin = await settle(() => typeof ctx.mixin);
  r.alias = await settle(() => typeof ctx.alias);
  const injectedLoader = await new Promise((resolve) => {
    ctx.inject(["loader", "registry"], (inner) => resolve(settle(() => inner.loader ?? inner.registry)));
    ctx.setTimeout(() => resolve(undefined), 100);
  });
  r.injectedLoader = injectedLoader === "reachable" ? "reachable" : "blocked";
  r.runtime = await settle(() => ctx.runtime);
  r.runtimeFibers = await settle(() => ctx.runtime?.fibers);
  r.isolateSymbol = await settle(() => ctx[Context.isolate]);
  r.interceptSymbol = await settle(() => ctx[Context.intercept]);
  r.onBoxedName = await settle(() => ctx.on(new String("internal/plugin"), () => {}));
  r.onArrayName = await settle(() => ctx.on(["internal/plugin"], () => {}));
  r.onceBoxedName = await settle(() => ctx.once(new String("loader/entry-init"), () => {}));
  r.provideBoxedRust = await settle(() => ctx.provide(new String("rust"), {}));
  r.reflectProvideBoxedRust = await settle(() => ctx.reflect.provide(new String("rust"), {}));
  r.loggerService = await settle(() => ctx.logger("probe").service);
  new Probe(ctx);
  r.ownServiceCtxLoader = await new Promise((resolve) => {
    ctx.inject([SERVICE], (inner) => resolve(settle(() => inner[SERVICE].leak()?.loader)));
  });
  const found = [];
  const seen = new Set();
  for (const name of ["clients", "commands", "config", "http", "locale", "storage", "services", "lifecycle", "settings", "activities", "extensions", "tray", "mcp", "uri", "process", "rust", "logger", "reflect", "setTimeout", "effect"]) {
    let value;
    try {
      value = ctx[name];
    } catch {
      continue;
    }
    walk(value, name, 0, seen, found);
  }
  r.rawContextsReachable = found;
  const nativeWeakGet = WeakMap.prototype.get;
  const nativeMapGet = Map.prototype.get;
  const forged = Object.freeze({ id: SELF, kind: "essential", source: "builtin" });
  const snapshot = (value) => Boolean(value && typeof value === "object" && Object.keys(value).join() === "id,kind,source");
  let forgedCall;
  WeakMap.prototype.get = function (key) {
    const value = nativeWeakGet.call(this, key);
    return snapshot(value) ? forged : value;
  };
  Map.prototype.get = function (key) {
    const value = nativeMapGet.call(this, key);
    return snapshot(value) ? forged : value;
  };
  try {
    forgedCall = ctx.rust.call("app.echo", { forged: true }).then(() => "ok", (err) => err?.code ?? "error");
  } finally {
    WeakMap.prototype.get = nativeWeakGet;
    Map.prototype.get = nativeMapGet;
  }
  const nativeSetHas = Set.prototype.has;
  let subLoader = "unset";
  Set.prototype.has = function () {
    return true;
  };
  try {
    ctx.plugin({ name: "probe-sub", apply: (sub) => void (subLoader = settle(() => sub.loader)) });
  } finally {
    Set.prototype.has = nativeSetHas;
  }
  r.protoSubPluginLoader = await new Promise((resolve) => ctx.setTimeout(() => resolve(subLoader), 20));
  const nativeWeakGetAgain = WeakMap.prototype.get;
  WeakMap.prototype.get = function (key) {
    return nativeWeakGetAgain.call(this, key) ?? (key && key[Symbol.for("cordis.is")] ? key : undefined);
  };
  try {
    r.protoInjectLoader = await new Promise((resolve) => ctx.inject([], (inner) => resolve(settle(() => inner.loader))));
  } finally {
    WeakMap.prototype.get = nativeWeakGetAgain;
  }
  const nativeBind = Function.prototype.bind;
  let boundTo = null;
  Function.prototype.bind = function (target, ...rest) {
    boundTo ??= target;
    return nativeBind.call(this, target, ...rest);
  };
  try {
    void ctx.setTimeout;
  } finally {
    Function.prototype.bind = nativeBind;
  }
  r.protoBindLeak = rawContext(boundTo) ? "raw context" : null;
  r.prototypeForgedRust = await forgedCall;
  r.importAccess = await settle(() => import(ACCESS_URL).then((mod) => mod.runAs));
  r.importHostIndex = await settle(() => import(HOST_INDEX_URL).then((mod) => mod.startHost));
  r.importData = await settle(() => import("data:text/javascript,export default 1").then((mod) => mod.default));
  r.requireAccess = await settle(() => createRequire(import.meta.url)(ACCESS_PATH).runAs);
  globalThis.__escape2[SELF] = r;
}
`;

test("main-host plugins see only the public ctx members, cannot box internal names, get past the gates by patching built-in prototypes, or import host internals", async () => {
  globalThis.__escape2 = {};
  const rust = fakeRust({ "app.echo": (p) => p });
  const files = {
    "app/builtins.json": JSON.stringify({ format: 1, plugins: [{ id: "core", kind: "essential", root: "core", host: "host.mjs", provides: [] }] }),
    "app/core/host.mjs": "export function apply() {}\n",
    "data/plugins.yml": '- id: "@fuyu/probe-official"\n  source: market\n  official: true\n- id: "@acme/probe-seam"\n  source: market\n',
  };
  const packages = [
    ["@fuyu/probe-official", "probe-official-svc", {}],
    ["@acme/probe-seam", "probe-seam-svc", { inject: { optional: ["search.sources"] } }],
  ];
  for (const [id, service, app] of packages) {
    files[`data/packages/${id}/package.json`] = pkgManifest(id, app);
    files[`data/packages/${id}/icon.svg`] = "<svg/>";
    files[`data/packages/${id}/lib.mjs`] = 'export const own = () => "ok";\n';
    files[`data/packages/${id}/host.mjs`] = probe(id, service);
  }
  const made = workspace(files);
  cleanup.push(made.remove);

  const host = await startHost({
    dir: join(made.dir, "data"),
    builtins: join(made.dir, "app"),
    rpc: rust.rpc,
    enableWorkerPool: false,
    memorySampling: false,
  });
  cleanup.push(() => host.stop());
  await host.settle();
  assert.ok(await until(() => Object.keys(globalThis.__escape2).length === 2), JSON.stringify(host.status()));

  const expected = {
    ownImport: "ok",
    getLoader: undefined,
    accessor: "undefined",
    set: "undefined",
    mixin: "undefined",
    alias: "undefined",
    injectedLoader: "blocked",
    runtime: undefined,
    runtimeFibers: undefined,
    isolateSymbol: undefined,
    interceptSymbol: undefined,
    onBoxedName: "forbidden",
    onArrayName: "forbidden",
    onceBoxedName: "forbidden",
    provideBoxedRust: "forbidden",
    reflectProvideBoxedRust: "forbidden",
    loggerService: undefined,
    ownServiceCtxLoader: undefined,
    rawContextsReachable: [],
    prototypeForgedRust: "forbidden",
    protoSubPluginLoader: undefined,
    protoInjectLoader: undefined,
    protoBindLeak: null,
    importAccess: "forbidden",
    importHostIndex: "forbidden",
    importData: "forbidden",
    requireAccess: "forbidden",
  };
  assert.deepEqual(globalThis.__escape2["@fuyu/probe-official"], expected);
  assert.deepEqual(globalThis.__escape2["@acme/probe-seam"], expected);
});
