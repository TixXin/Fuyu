import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { APP_HOST_EXTENSIONS } from "../app/host.mjs";
import { APP_TESTING } from "../app/testing.mjs";
import { dataDirOf } from "../host/data.mjs";
import { PLUGINS_FILE, startHost } from "../host/kernel.mjs";
import { commandsV1, pluginConfigV1, pluginWindowsV1 } from "../services.mjs";
import { Busy } from "./busy.mjs";
import { FakeClock } from "./clock.mjs";
import { expectCalled, expectPublished, expectStatus } from "./expect.mjs";
import { nameOf, provideFake } from "./fakes.mjs";
import { FakeFetch } from "./fetch.mjs";
import { FakeRust } from "./rust.mjs";

export const PLUGIN_ENV = "FUYU_TEST_PLUGIN";
export const IDLE_TIMEOUT_MS = 5000;
const DUE_ROUNDS = 100;

function asJson(value) {
  if (value === undefined) return undefined;
  try {
    return JSON.parse(JSON.stringify(value));
  } catch {
    return value;
  }
}

function builtPlugin(plugin) {
  const given = plugin ?? process.env[PLUGIN_ENV];
  if (!given) throw new Error(`createTestHost needs the built plugin: run the tests with "fuyu-plugin test", which builds it first, or pass { plugin: "<folder fuyu-plugin build wrote>" }`);
  const root = realpathSync(resolve(given));
  const file = join(root, "package.json");
  if (!existsSync(file)) throw new Error(`${root} has no package.json, so it is not a built plugin`);
  const pkg = JSON.parse(readFileSync(file, "utf8"));
  const host = pkg.fuyu?.host;
  if (typeof host === "string" && !existsSync(join(root, host))) throw new Error(`${root} is not built: ${host} is missing; run fuyu-plugin build, or run the tests with fuyu-plugin test`);
  const own = [...(pkg.fuyu?.provides ?? []), ...(pkg.fuyu?.replaces ?? [])];
  return { root, id: String(pkg.name ?? ""), own };
}

function entryYaml(id, root, disabled) {
  return `- id: ${JSON.stringify(id)}\n  source: dev\n  path: ${JSON.stringify(root)}\n${disabled ? "  disabled: true\n" : ""}`;
}

function writeFile(file, value) {
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, typeof value === "string" || value instanceof Uint8Array ? value : `${JSON.stringify(value, null, 2)}\n`);
}

function seed(dataDir, { data = {}, config }) {
  for (const [path, value] of Object.entries(data)) writeFile(join(dataDir, ...path.split("/")), value);
  if (config !== undefined) writeFile(join(dataDir, "config.json"), config);
}

export async function createTestHost(options = {}) {
  const { root, id, own } = builtPlugin(options.plugin);
  const dir = realpathSync(mkdtempSync(join(tmpdir(), "fuyu-test-host-")));
  const dataDir = dataDirOf(join(dir, "data"), id);
  const yml = join(dir, "plugins.yml");
  seed(dataDir, options);
  writeFileSync(yml, entryYaml(id, root, false));

  const busy = new Busy();
  const clock = new FakeClock(options.now ?? Date.now());
  const fetch = new FakeFetch(busy);
  if (options.fetch !== undefined) fetch.fallback(options.fetch);
  const rust = new FakeRust({ busy });
  for (const [name, value] of Object.entries(options.secrets ?? {})) rust.secretsOf(id).set(name, value);
  const calls = [];
  const published = [];
  let idle = async () => {};
  const app = APP_TESTING.create({ id, now: () => clock.now(), calls, deliver: (method, params) => rust.deliver(method, params), idle: () => idle() });
  rust.extra = app.answer;
  const given = [...(options.services ?? [])];
  const taken = new Set([...own, ...given.map(([definition]) => definition?.name)]);
  const fakes = [...app.services.filter(([definition]) => !taken.has(definition.name)), ...given];
  const testFakes = {
    name: "testFakes",
    create: () => ({
      install(ctx) {
        ctx.clients.onMessage((message) => {
          if (message.plugin === id) published.push({ topic: message.topic, data: asJson(message.data) });
        });
        for (const [definition, impl] of fakes) provideFake(ctx, definition, impl, { calls, busy });
      },
    }),
  };

  const host = await startHost({
    dir,
    appVersion: options.appVersion ?? null,
    locale: options.locale ?? "zh-CN",
    extensions: [...APP_HOST_EXTENSIONS, testFakes],
    rpc: rust,
    fetchImpl: fetch.fetch,
    clock,
  });
  const drain = (timeoutMs = IDLE_TIMEOUT_MS) => busy.quiet({ timeoutMs, before: () => host.settle() });
  clock.settle = () => drain();
  const due = () => {
    const first = clock.first();
    return Boolean(first && first.at <= clock.now());
  };
  idle = async ({ timeoutMs = IDLE_TIMEOUT_MS } = {}) => {
    await drain(timeoutMs);
    for (let round = 0; due() && round < DUE_ROUNDS; round += 1) await clock.runDue();
  };
  const reapply = async (disabled) => {
    writeFileSync(yml, entryYaml(id, root, disabled));
    const include = [...host.ctx.loader.entries()].find((entry) => entry.options.name === PLUGINS_FILE)?.subtree;
    await include.reapply();
    await idle();
  };
  const service = (definition) => host.ctx.services.get(definition);
  const status = () => host.status().find((entry) => entry.id === id) ?? null;
  let stopped = false;

  const testHost = {
    id,
    dataDir,
    dir,
    root,
    host,
    ctx: host.ctx,
    clock,
    fetch,
    calls,
    published,
    get logs() {
      return host.logs;
    },
    status,
    idle,
    async call(method, params, { window = "island" } = {}) {
      return asJson(await host.ctx.clients.call(id, method, asJson(params), window));
    },
    async command(command, args) {
      return asJson(await service(commandsV1).run({ plugin: id, command, args: asJson(args) }));
    },
    provide: (definition, impl) => provideFake(host.ctx, definition, impl, { calls, busy }),
    async config() {
      return (await service(pluginConfigV1).get({ id })).values;
    },
    async setConfig(patch) {
      const values = (await service(pluginConfigV1).set({ id, values: patch })).values;
      await idle();
      return values;
    },
    readData(path) {
      const file = join(dataDir, ...path.split("/"));
      return existsSync(file) ? readFileSync(file, "utf8") : null;
    },
    readJson(path) {
      const text = testHost.readData(path);
      return text === null ? null : JSON.parse(text);
    },
    writeData: (path, value) => writeFile(join(dataDir, ...path.split("/")), value),
    secrets: () => Object.fromEntries(rust.secretsOf(id)),
    async windows() {
      return (await service(pluginWindowsV1).list({ id })).items;
    },
    async windowEvent(windowId, type, extra = {}) {
      await rust.deliver("windowEvent", { ...extra, pluginId: id, windowId, type });
      await idle();
    },
    async setLocale(locale) {
      host.locale.set(locale);
      await idle();
    },
    disable: () => reapply(true),
    enable: () => reapply(false),
    async restart() {
      await reapply(true);
      await reapply(false);
    },
    expectStatus: (state = "running") => expectStatus({ id, status: status(), logs: host.logs }, state),
    expectCalled: (definition, method, pattern) => expectCalled(calls, nameOf(definition), method, pattern),
    expectPublished: (topic, pattern) => expectPublished(published, topic, pattern),
    async stop() {
      if (stopped) return;
      stopped = true;
      try {
        await host.stop();
      } finally {
        rmSync(dir, { recursive: true, force: true });
      }
    },
  };
  Object.defineProperties(testHost, Object.getOwnPropertyDescriptors(app.members));
  if (Symbol.asyncDispose) testHost[Symbol.asyncDispose] = () => testHost.stop();
  await idle();
  return testHost;
}
