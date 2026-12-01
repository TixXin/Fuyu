import assert from "node:assert/strict";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { MCP_RESULT_MAX, resultText, toolSpec } from "../src/app/mcp-tools.mjs";
import { connect } from "../src/host/rpc.mjs";
import { workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of [...cleanup].reverse()) await step();
});

function fakeRust() {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const answers = new Map();
  let next = 0;
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", (line) => {
    const message = JSON.parse(line);
    if (message.method === undefined) answers.get(message.id)?.(message);
    else if (message.id !== undefined) write({ id: message.id, result: null });
  });
  const rpc = connect({ input: toHost, write: (text) => fromHost.write(text) });
  const call = (method, params) =>
    new Promise((resolve) => {
      const id = `rust-${++next}`;
      answers.set(id, resolve);
      write({ id, method, params });
    });
  return { rpc, call };
}

const alpha = [
  'export const name = "alpha";',
  'export const inject = ["mcp"];',
  "export function apply(ctx) {",
  '  ctx.mcp.tool("forecast", { title: { "zh-CN": "天气预报", en: "Forecast" }, description: "Weather for a city.", inputSchema: { type: "object", properties: { city: { type: "string" } } }, readOnly: true }, (args) => `Sunny in ${args.city}`);',
  '  ctx.mcp.tool("details", { description: "Raw numbers." }, () => ({ high: 21, low: 9 }));',
  '  ctx.mcp.tool("broken", { description: "Always fails." }, () => { throw new Error("the weather service is down"); });',
  "}",
].join("\n");
const beta = ['export const name = "beta";', 'export const inject = ["mcp"];', "export function apply(ctx) {", '  ctx.mcp.tool("forecast", { description: "Another plugin, same name." }, () => "beta");', "}"].join("\n");

async function host() {
  const rust = fakeRust();
  const made = workspace({
    "data/plugins.yml": "- id: alpha\n  name: ./alpha.mjs\n- id: beta\n  name: ./beta.mjs\n",
    "data/alpha.mjs": alpha,
    "data/beta.mjs": beta,
  });
  cleanup.push(made.remove);
  const started = await startHost({ dir: join(made.dir, "data"), rpc: rust.rpc });
  cleanup.push(() => started.stop());
  await started.settle();
  return { host: started, rust };
}

test("Rust lists every plugin's tools under the plugin that registered them", async () => {
  const { rust } = await host();
  const { result } = await rust.call("mcpToolsList", {});
  const names = result.tools.map((tool) => `${tool.plugin}/${tool.name}`).sort();
  assert.deepEqual(names, ["alpha/broken", "alpha/details", "alpha/forecast", "beta/forecast"]);
  const forecast = result.tools.find((tool) => tool.plugin === "alpha" && tool.name === "forecast");
  assert.deepEqual(forecast.title, { "zh-CN": "天气预报", en: "Forecast" });
  assert.equal(forecast.readOnly, true);
  assert.deepEqual(forecast.inputSchema, { type: "object", properties: { city: { type: "string" } } });
  const details = result.tools.find((tool) => tool.name === "details");
  assert.deepEqual(details.inputSchema, { type: "object", properties: {} }, "a tool without arguments still gets an object schema");
  assert.equal(details.readOnly, false);
});

test("a call runs the named plugin's handler and hands back text the agent can read", async () => {
  const { rust } = await host();
  assert.deepEqual((await rust.call("mcpToolCall", { plugin: "alpha", tool: "forecast", arguments: { city: "Hangzhou" } })).result, { text: "Sunny in Hangzhou" });
  assert.deepEqual((await rust.call("mcpToolCall", { plugin: "beta", tool: "forecast", arguments: {} })).result, { text: "beta" }, "the same name in another plugin is another tool");
  assert.equal(JSON.parse((await rust.call("mcpToolCall", { plugin: "alpha", tool: "details" })).result.text).high, 21);
  const broken = await rust.call("mcpToolCall", { plugin: "alpha", tool: "broken", arguments: {} });
  assert.match(broken.error.message, /weather service is down/, "the plugin's own error reaches the agent");
  assert.match((await rust.call("mcpToolCall", { plugin: "gamma", tool: "forecast" })).error.message, /no MCP tool called forecast/);
  assert.match((await rust.call("mcpToolCall", { plugin: "alpha" })).error.message, /needs \{ plugin, tool, arguments \}/);
});

test("a stopped plugin's tools are gone", async () => {
  const { host: running } = await host();
  assert.equal(running.pluginMcpTools.list().tools.length, 4);
  await running.stop();
  assert.deepEqual(running.pluginMcpTools.list().tools, []);
});

test("tool declarations are checked before anything is registered", () => {
  assert.throws(() => toolSpec("Forecast", { description: "x" }), /lowercase/);
  assert.throws(() => toolSpec("1st", { description: "x" }), /lowercase/);
  assert.throws(() => toolSpec("a".repeat(41), { description: "x" }), /lowercase/);
  assert.throws(() => toolSpec("forecast", { description: "  " }), /description/);
  assert.throws(() => toolSpec("forecast", { description: "x", inputSchema: { type: "string" } }), /type "object"/);
  assert.throws(() => toolSpec("forecast", { description: "x", title: 3 }), /title/);
  assert.deepEqual(toolSpec("forecast", { description: "x", title: "Weather" }).title, { "zh-CN": "Weather", en: "Weather" });
  assert.deepEqual(toolSpec("forecast", { description: "x", title: { en: "Weather" } }).title, { "zh-CN": "Weather", en: "Weather" });
});

test("results become text, and very long text is cut with a note", () => {
  assert.equal(resultText("plain"), "plain");
  assert.equal(resultText(undefined), "Done.");
  assert.equal(resultText({ a: 1 }), '{\n  "a": 1\n}');
  const long = resultText("x".repeat(MCP_RESULT_MAX + 5));
  assert.ok(long.startsWith("x".repeat(MCP_RESULT_MAX)) && long.endsWith(`[cut at ${MCP_RESULT_MAX} characters]`));
});
