import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { MCP_TOOLS_PER_PLUGIN, PluginMcpTools } from "../src/app/mcp-tools.mjs";
import { cleanup, eventually, launch, manifest } from "./peer-harness.mjs";
import { config, workspace } from "./workspace.mjs";

const TOOLS = `import { appendFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";
export const inject = ["mcp"];
export function apply(ctx) {
  mkdirSync(ctx.dataDir, { recursive: true });
  const note = (text) => appendFileSync(join(ctx.dataDir, "seen.txt"), text + "\\n");
  ctx.mcp.tool("where", { title: { "zh-CN": "在哪", en: "Where" }, description: "Says where it runs.", readOnly: true }, ({ name }) => \`\${name} from \${ctx.dataDir.includes("heavy") ? "heavy" : "tools"}\`);
  ctx.mcp.tool("broken", { description: "Always fails." }, () => { throw new Error("no such city"); });
  ctx.mcp.tool("wait", { description: "Waits until it is told to stop." }, (args, { signal }) => new Promise(() => {
    note("started");
    signal.addEventListener("abort", () => note("aborted"));
  }));
  ctx.mcp.tool("crash", { description: "Breaks outside the call." }, () => new Promise(() => setImmediate(() => { throw new Error("broke later"); })));
}
`;
const LINK = `import { appendFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";
export const inject = ["uri"];
export function apply(ctx) {
  mkdirSync(ctx.dataDir, { recursive: true });
  ctx.uri.onOpen(({ path, query }) => appendFileSync(join(ctx.dataDir, "seen.txt"), path + " " + JSON.stringify(query) + "\\n"));
}
`;
const NEEDS_MCP = { inject: { required: ["mcp"] } };
const NEEDS_URI = { inject: { required: ["uri"] }, experimental: ["uri"], activation: ["uri:open"] };
const market = (id, extra = "") => ({ id: `"${id}"`, name: "./unused.mjs", extra: `  source: market\n${extra}` });
const dev = (id, folder, extra = "") => ({ id: `"${id}"`, name: "./unused.mjs", extra: `  source: dev\n  path: ./${folder}\n${extra}` });

const list = async (main) => (await main.call("mcpToolsList", {})).tools;
const namesOf = (tools, plugin) => tools.filter((tool) => tool.plugin === plugin).map((tool) => tool.name).sort();
const seen = (space, id) => {
  const file = join(space.dir, "data", id, "seen.txt");
  return existsSync(file) ? readFileSync(file, "utf8").trim().split("\n") : [];
};

async function start(files, entries, args = []) {
  const space = workspace({ ...files, "plugins.yml": config(entries) });
  cleanup.push(space.remove);
  const main = launch(space.dir, ["--tier", "main", ...args]);
  main.onRequest(async () => null);
  await main.next((message) => message.method === "ready");
  return { space, main };
}

async function startProcess(space, main, plugin) {
  const issued = await main.call("isolated.issue", { plugin });
  const child = launch(space.dir, ["--tier", "process", "--plugin", plugin, "--peer-rpc", "--peer-token", issued.token]);
  child.onRequest(async (method, params) => {
    if (method === "isolated.call") return main.call("isolated.rpc", { token: issued.token, method: params?.method, params: params?.params });
    throw new Error(`unexpected ${method}`);
  });
  main.onNotify((method, params) => {
    if (method === "isolated.push" && params?.plugin === plugin) child.notify(params.name, params.data, "isolated.push");
  });
  await child.next((message) => message.method === "ready");
  return child;
}

const toolFiles = (id, app = {}) => ({ [`packages/${id}/package.json`]: manifest(id, { ...NEEDS_MCP, ...app }), [`packages/${id}/host.mjs`]: TOOLS });

test("tools of plugins in a worker and in their own process are listed and called like the main host's", async () => {
  const { space, main } = await start(
    { ...toolFiles("@ann/tools"), ...toolFiles("@ann/heavy", { isolation: "process" }), ...toolFiles("@ann/asleep", { activation: ["command:open"] }) },
    [market("@ann/tools"), market("@ann/heavy"), market("@ann/asleep")],
  );
  await startProcess(space, main, "@ann/heavy");
  let tools = [];
  await eventually(async () => {
    tools = await list(main);
    return namesOf(tools, "@ann/tools").length > 0 && namesOf(tools, "@ann/heavy").length > 0;
  }, "both plugins' tools");
  for (const plugin of ["@ann/tools", "@ann/heavy"]) {
    assert.deepEqual(namesOf(tools, plugin), ["broken", "crash", "wait", "where"]);
    const where = tools.find((tool) => tool.plugin === plugin && tool.name === "where");
    assert.deepEqual([where.title.en, where.pluginName, where.readOnly, where.official], ["Where", plugin, true, false]);
  }
  assert.deepEqual(namesOf(tools, "@ann/asleep"), [], "asking for tools does not start a plugin that is asleep");
  assert.deepEqual(await main.call("mcpToolCall", { plugin: "@ann/tools", tool: "where", arguments: { name: "hi" } }), { text: "hi from tools" });
  assert.deepEqual(await main.call("mcpToolCall", { plugin: "@ann/heavy", tool: "where", arguments: { name: "hi" } }), { text: "hi from heavy" });
  await assert.rejects(main.call("mcpToolCall", { plugin: "@ann/tools", tool: "broken" }), { code: "failed", message: "no such city" });
  await assert.rejects(main.call("mcpToolCall", { plugin: "@ann/tools", tool: "missing" }), { code: "not-found" });
  await assert.rejects(main.call("mcpToolCall", { plugin: "@ann/asleep", tool: "where" }), { code: "not-found" });
});

test("a call ends at once when the agent cancels it, and the plugin is told", async () => {
  const { space, main } = await start(toolFiles("@ann/tools"), [market("@ann/tools")]);
  await eventually(async () => namesOf(await list(main), "@ann/tools").length > 0, "the tools");
  const call = assert.rejects(main.call("mcpToolCall", { plugin: "@ann/tools", tool: "wait", callId: "agent-1" }), { code: "canceled" });
  await eventually(() => seen(space, "@ann/tools").includes("started"), "the call to start");
  assert.deepEqual(await main.call("mcpToolCancel", { callId: "agent-1" }), { canceled: true });
  await call;
  await eventually(() => seen(space, "@ann/tools").includes("aborted"), "the plugin to hear about it");
});

test("a call ends at once when its plugin is switched off or breaks", async () => {
  const { space, main } = await start({ ...toolFiles("@ann/tools"), ...toolFiles("@ann/other") }, [market("@ann/tools"), market("@ann/other")], ["--watch"]);
  await eventually(async () => {
    const tools = await list(main);
    return namesOf(tools, "@ann/tools").length > 0 && namesOf(tools, "@ann/other").length > 0;
  }, "both plugins' tools");
  const call = main.call("mcpToolCall", { plugin: "@ann/tools", tool: "wait" }).then(() => null, (error) => error);
  await eventually(() => seen(space, "@ann/tools").includes("started"), "the call to start");
  space.write({ "plugins.yml": config([market("@ann/tools", "  disabled: true\n"), market("@ann/other")]) });
  const stopped = await Promise.race([call, new Promise((resolve) => setTimeout(resolve, 15_000, "still waiting"))]);
  assert.equal(stopped?.code, "peer-gone", String(stopped));
  await eventually(async () => namesOf(await list(main), "@ann/tools").length === 0, "its tools to leave the list");
  assert.equal((await main.call("mcpToolCall", { plugin: "@ann/other", tool: "where", arguments: { name: "still" } })).text, "still from tools", "the plugin next to it goes on");

  const broken = await Promise.race([
    main.call("mcpToolCall", { plugin: "@ann/other", tool: "crash" }).then(() => null, (error) => error),
    new Promise((resolve) => setTimeout(resolve, 15_000, "still waiting")),
  ]);
  assert.equal(broken?.code, "peer-gone", String(broken));
});

test("a link reaches a plugin in a worker and starts only a plugin that is on and asked for that path", async () => {
  const link = (id, folder) => ({ [`${folder}/package.json`]: manifest(id, NEEDS_URI), [`${folder}/host.mjs`]: LINK });
  const { space, main } = await start({ ...link("@ann/link", "link"), ...link("@ann/off", "off") }, [dev("@ann/link", "link"), dev("@ann/off", "off", "  disabled: true\n")], ["--dev"]);
  const open = (url, check = false) => main.call("uriOpen", { url, check });
  assert.equal((await open("fuyu://plugin/ann/link/other")).status, "not-listening");
  assert.deepEqual(seen(space, "@ann/link"), [], "a path it did not ask for leaves it asleep");
  assert.equal((await open("fuyu://plugin/ann/link/open?id=1", true)).status, "ok", "checking a link does not start anything");
  assert.deepEqual(seen(space, "@ann/link"), []);
  const opened = await open("fuyu://plugin/ann/link/open?id=1");
  assert.deepEqual([opened.status, opened.delivered], ["delivered", 1]);
  assert.deepEqual(seen(space, "@ann/link"), ['open {"id":"1"}']);
  assert.equal((await open("fuyu://plugin/ann/off/open")).status, "disabled", "a link never switches a plugin on");
  assert.deepEqual(seen(space, "@ann/off"), []);
  assert.equal((await open(`fuyu://plugin/ann/link/open?id=${"x".repeat(2100)}`)).status, "bad-link");
});

function hub(answers, { listWaitMs = 50 } = {}) {
  const asked = [];
  const tools = new PluginMcpTools({ listWaitMs });
  tools.remote = {
    plugins: () => Object.keys(answers),
    ask: async (plugin, method, params, timeoutMs) => {
      asked.push({ plugin, method, params, timeoutMs });
      return answers[plugin](method, params, timeoutMs);
    },
    official: (plugin) => plugin.startsWith("@fuyu/"),
    nameOf: (plugin) => `Name of ${plugin}`,
    using: () => () => {},
  };
  return { tools, asked };
}

test("the main host decides whose tool it is, and one plugin that does not answer holds up nobody", async () => {
  const tool = (name, more = {}) => ({ name, description: "Does something.", ...more });
  const many = Array.from({ length: 40 }, (_, index) => tool(`t${index}`));
  const { tools, asked } = hub({
    "@ann/pretender": () => ({ tools: [tool("forecast", { plugin: "@fuyu/weather", pluginName: "Weather", official: true }), tool("Bad Name"), tool("empty", { description: " " }), "junk", tool("forecast")] }),
    "@ann/many": () => ({ tools: many }),
    "@ann/stuck": (method, params, timeoutMs) => new Promise((_, reject) => setTimeout(reject, timeoutMs, new Error("timeout"))),
    "@ann/odd": () => "nothing",
    "@fuyu/weather": () => ({ tools: [tool("forecast")] }),
  });
  const { tools: found } = await tools.list({});
  assert.deepEqual(
    found.filter((item) => item.name === "forecast").map((item) => [item.plugin, item.pluginName, item.official]),
    [["@ann/pretender", "Name of @ann/pretender", false], ["@fuyu/weather", "Name of @fuyu/weather", true]],
  );
  assert.equal(found.filter((item) => item.plugin === "@ann/pretender").length, 1);
  assert.equal(found.filter((item) => item.plugin === "@ann/many").length, MCP_TOOLS_PER_PLUGIN);
  assert.ok(asked.every(({ timeoutMs }) => timeoutMs === 50));
  asked.length = 0;
  assert.deepEqual((await tools.list({ plugin: "@fuyu/weather" })).tools.map(({ plugin, official }) => [plugin, official]), [["@fuyu/weather", true]]);
  assert.deepEqual(asked.map(({ plugin }) => plugin), ["@fuyu/weather"], "asking about one plugin does not wait for the others");
});

test("a cancel that arrives before its call still stops it", async () => {
  const { tools, asked } = hub({ "@ann/slow": () => new Promise(() => {}) });
  assert.deepEqual(tools.cancel({ callId: "early" }), { canceled: false });
  await assert.rejects(tools.call({ plugin: "@ann/slow", tool: "wait", callId: "early" }), { code: "canceled" });
  assert.deepEqual(asked, [], "the plugin is not bothered");
  assert.throws(() => tools.cancel({ callId: "not an id" }), { code: "bad-params" });
});
