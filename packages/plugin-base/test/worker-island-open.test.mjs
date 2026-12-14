import assert from "node:assert/strict";
import { test } from "node:test";
import { eventually, launch, manifest, window as openWindow } from "./peer-harness.mjs";
import { config, workspace } from "./workspace.mjs";

const SUMMON = "island.pluginRequest";
const OPEN_SETTINGS = "settings.openPlugin";
const ISLAND_CLIENT = "export default () => {};\n";
const OPENER = `export const inject = ["commands", "island", "settings"];
export function apply(ctx) {
  ctx.commands.register("open", async (args) => {
    await ctx.island.open(args?.page ?? "calc-page");
    return "opened";
  });
  ctx.commands.register("settings", async () => {
    await ctx.settings.open();
    return "opened";
  });
}
`;
const command = (id) => ({ id, title: { "zh-CN": id, en: id } });
const market = (id, extra = "") => ({ id: `"${id}"`, name: "./unused.mjs", extra: `  source: market\n${extra}` });

const plugin = (id, app = {}) => ({
  [`packages/${id}/package.json`]: manifest(id, { commands: [command("open"), command("settings")], ...app }),
  [`packages/${id}/host.mjs`]: OPENER,
  [`packages/${id}/island.mjs`]: ISLAND_CLIENT,
});

const DORMANT = { client: { island: "island.mjs" }, slots: ["island.page/v1"], activation: ["command:open", "command:settings"], idleUnload: "15m" };

async function start() {
  const space = workspace({
    ...plugin("@ann/resident", { client: { island: "island.mjs" } }),
    ...plugin("@ann/calc", DORMANT),
    ...plugin("@ann/finder", { ...DORMANT, inject: { optional: ["search.sources"] } }),
    ...plugin("@ann/pageless"),
    ...plugin("@ann/off", DORMANT),
    ...plugin("@ann/heavy", { ...DORMANT, isolation: "process" }),
    "plugins.yml": config([market("@ann/resident"), market("@ann/calc"), market("@ann/finder"), market("@ann/pageless"), market("@ann/off", "  disabled: true\n"), market("@ann/heavy")]),
  });
  const main = launch(space.dir, ["--tier", "main"]);
  const summons = [];
  const settings = [];
  let summoned = null;
  let visit = null;
  let settingsProblem = null;
  main.onRequest(async (method, params) => {
    if (method === OPEN_SETTINGS) {
      settings.push(params);
      if (settingsProblem) throw settingsProblem;
      return null;
    }
    if (method !== SUMMON) return null;
    summons.push(params);
    visit = summoned?.(params);
    await visit;
    return null;
  });
  const { port, token } = (await main.next((message) => message.method === "ready")).params.windows;
  return {
    main,
    summons,
    settings,
    failSettings: (error) => (settingsProblem = error),
    visitOver: () => visit,
    onSummon: (listener) => (summoned = listener),
    window: (name, options) => openWindow(port, token, name, options),
    run: (id, name = "open", args) => main.call("service.call", { service: "commands/v1", method: "run", params: { plugin: id, command: name, args } }),
  };
}

async function openIsland(started, answer = () => ({ value: null })) {
  const events = [];
  const requests = [];
  const call = await started.window("island", {
    onEvent: (name, data) => {
      events.push([name, data]);
      if (name !== "island.request") return;
      requests.push(data);
      void call("island.result", { id: data.id, ...answer(data) });
    },
  });
  return { call, events, requests };
}

test("a worker plugin reaches an island that connected after its worker started, on the first try and after hibernation", async () => {
  const started = await start();
  const island = await openIsland(started);

  assert.equal(await started.run("@ann/resident"), "opened");
  assert.equal(await started.run("@ann/calc"), "opened");
  assert.deepEqual(
    island.requests.map(({ action, plugin: id, page }) => [action, id, page]),
    [["open", "@ann/resident", "calc-page"], ["open", "@ann/calc", "calc-page"]],
  );

  const listed = island.events.findIndex(([name, data]) => name === "clients" && data.some((entry) => entry.plugin === "@ann/calc"));
  const asked = island.events.findIndex(([name, data]) => name === "island.request" && data.plugin === "@ann/calc");
  assert.ok(listed >= 0 && listed < asked, "the island hears about the woken plugin's window code before it is asked for its page");
  assert.deepEqual(started.summons, []);
});

test("a worker plugin opens its own settings without an island, and hears when they did not open", async () => {
  const started = await start();
  assert.equal(await started.run("@ann/calc", "settings"), "opened");
  assert.deepEqual(started.settings, [{ plugin: "@ann/calc" }]);
  started.failSettings(Object.assign(new Error("the settings window is broken"), { code: "failed" }));
  await assert.rejects(started.run("@ann/resident", "settings"), { code: "failed", message: /the settings window is broken/ });
});

test("the island's own refusal comes back to a worker plugin unchanged", async () => {
  const started = await start();
  await openIsland(started, () => ({ error: { code: "not-owner", message: "weather is not one of @ann/resident's island pages" } }));
  await assert.rejects(started.run("@ann/resident", "open", { page: "weather" }), { code: "not-owner", message: "weather is not one of @ann/resident's island pages" });
});

test("a closed island is asked for through Rust, and the plugin gets the island's answer once it is there", async () => {
  const started = await start();
  const dock = [];
  await started.window("island", { surface: "side", onEvent: (name) => dock.push(name) });
  started.onSummon(async ({ id }) => {
    const island = await started.window("island");
    await island("island.result", { id, value: null });
    await island.close();
  });
  assert.equal(await started.run("@ann/calc"), "opened");
  assert.deepEqual(started.summons.map(({ action, plugin: id, page }) => [action, id, page]), [["open", "@ann/calc", "calc-page"]]);
  assert.ok(!dock.includes("island.request"), "a side dock is not the island");
});

test("a dormant plugin kept in the main host for its seam opens its page with the island open or closed, and its settings", async () => {
  const started = await start();
  const island = await openIsland(started);
  assert.equal(await started.run("@ann/finder"), "opened");
  const status = (await island.call("status")).find((item) => item.id === "@ann/finder");
  assert.deepEqual([status.state, status.tier], ["running", undefined]);
  assert.deepEqual(island.requests.map(({ action, plugin: id, page }) => [action, id, page]), [["open", "@ann/finder", "calc-page"]]);
  await island.call.close();
  started.onSummon(async ({ id }) => {
    const back = await started.window("island");
    await back("island.result", { id, value: null });
    await back.close();
  });
  assert.equal(await started.run("@ann/finder"), "opened");
  assert.deepEqual(started.summons.map(({ plugin: id }) => id), ["@ann/finder"]);
  assert.equal(await started.run("@ann/finder", "settings"), "opened");
  assert.deepEqual(started.settings, [{ plugin: "@ann/finder" }]);
});

test("a closed island is not brought back for a plugin without a page, a plugin that is off, or one that keeps asking", async () => {
  const started = await start();
  started.onSummon(async ({ id }) => {
    const island = await started.window("island");
    await island("island.result", { id, error: { code: "not-found", message: "no such page" } });
    await island.close();
  });
  await assert.rejects(started.run("@ann/pageless"), { code: "no-page" });
  await assert.rejects(started.run("@ann/off"), { code: "not-running" });
  assert.deepEqual(started.summons, []);

  for (let round = 0; round < 3; round += 1) {
    await assert.rejects(started.run("@ann/resident"), { code: "not-found" });
    await started.visitOver();
  }
  await assert.rejects(started.run("@ann/resident"), { code: "rate-limited" });
  assert.equal(started.summons.length, 3);
});

test("an isolated-process plugin brings a closed island back and opens its settings under its own id only", async () => {
  const started = await start();
  const running = started.run("@ann/heavy");
  await started.main.next((message) => message.method === "isolated" && message.params.plugins.includes("@ann/heavy"));
  const { token } = await started.main.call("isolated.issue", { plugin: "@ann/heavy" });
  const ask = (method, params) => started.main.call("isolated.rpc", { token, method, params });
  const sub = launch(started.main.dir, ["--tier", "process", "--plugin", "@ann/heavy", "--peer-rpc", "--peer-token", token]);
  sub.onRequest((method, params) => {
    if (method === "isolated.call") return ask(params?.method, params?.params);
    if (method === "isolated.net") return started.main.call("isolated.net", { token, ...params });
    throw new Error(`unexpected ${method}`);
  });
  started.main.onNotify((method, params) => {
    if (method === "isolated.push" && params?.plugin === "@ann/heavy") sub.notify(params.name, params.data, "isolated.push");
  });
  started.onSummon(async ({ id }) => {
    const island = await started.window("island");
    await island("island.result", { id, value: null });
    await island.close();
  });
  assert.equal(await running, "opened");
  assert.deepEqual(started.summons.map(({ plugin: id }) => id), ["@ann/heavy"]);

  await ask("window.publish", { name: "island.request", data: { id: 900, action: "open", plugin: "@ann/calc", page: "calc-page" } });
  await ask("window.publish", { name: "island.request", data: { id: 901, action: "notify", plugin: "@ann/heavy", notice: { pluginId: "@ann/heavy" } } });
  await assert.rejects(ask("rpc.call", { method: SUMMON, params: { id: 902, action: "open", plugin: "@ann/heavy" } }), { code: "forbidden" });
  assert.equal(started.summons.length, 1);

  assert.equal(await started.run("@ann/heavy", "settings"), "opened");
  started.failSettings(Object.assign(new Error("the settings window is broken"), { code: "failed" }));
  await assert.rejects(started.run("@ann/heavy", "settings"), { code: "failed" });
  assert.deepEqual(started.settings, [{ plugin: "@ann/heavy" }, { plugin: "@ann/heavy" }]);
  await assert.rejects(ask("rpc.call", { method: OPEN_SETTINGS, params: { plugin: "@ann/calc" } }), { code: "forbidden" });
  await ask("window.publish", { name: "settings.open", data: { plugin: "@ann/heavy" } });
  assert.equal(started.settings.length, 2);
});
