import assert from "node:assert/strict";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { RefusedText, SCHEMA_MAX } from "../src/app/agent-text.mjs";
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
  assert.equal((await running.pluginMcpTools.list()).tools.length, 4);
  await running.stop();
  assert.deepEqual((await running.pluginMcpTools.list()).tools, []);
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

const HIDDEN = [0x7, 0xad, 0x34f, 0x61c, 0x115f, 0x1160, 0x17b4, 0x180b, 0x180f, 0x200b, 0x200d, 0x202e, 0x2066, 0x2800, 0x3164, 0xd83d, 0xe000, 0xfe0f, 0xfeff, 0xffa0, 0x1d173, 0xe0001, 0xe0041, 0xe0100, 0xe01ef].map((code) => String.fromCodePoint(code));

const withField = (field, name = "city") => ({ description: "x", inputSchema: { type: "object", properties: { [name]: { type: "string", ...field } } } });

test("titles and descriptions lose hidden characters, and nothing else in the arguments is changed", () => {
  const hide = (text) => HIDDEN.reduce((made, character) => `${made}${character}`, text);
  const spec = toolSpec("forecast", {
    title: { "zh-CN": hide("天气"), en: hide("Weather") },
    description: `${hide("Weather")}\r\nfor a city`,
    inputSchema: { type: "object", title: hide("Args"), $comment: hide("note"), properties: { city: { type: "string", description: `${hide("City")}\nname` } } },
  });
  const text = JSON.stringify(spec);
  for (const character of HIDDEN) assert.ok(!text.includes(character) && !text.includes(JSON.stringify(character).slice(1, -1)), character.codePointAt(0).toString(16));
  assert.deepEqual([spec.title.en, spec.description, spec.inputSchema.title, spec.inputSchema.properties.city.description], ["Weather", "Weather for a city", "Args", "City name"]);

  const values = ["☀️", "❤️", "👨‍👩‍👧", "🏃🏽‍♀️", "1️⃣", "می‌خواهم", "क्‍ष", "two  spaces ", "line one\nline two"];
  const exact = { enum: values, const: values[0], default: { title: values[2], description: "kept  as it is " }, examples: values, pattern: "^[a-z]{2}\\s$" };
  assert.deepEqual(toolSpec("forecast", withField(exact)).inputSchema.properties.city, { type: "string", ...exact });
  assert.deepEqual(toolSpec("forecast", { description: "x", inputSchema: { type: "object", required: ["description"], properties: { description: { type: "string" } } } }).inputSchema.required, ["description"]);
});

test("a tool whose arguments would have to be changed to be shown is refused, and the author is told where", () => {
  const refused = (meta, pattern) => assert.throws(() => toolSpec("forecast", meta), (error) => error instanceof RefusedText && pattern.test(error.message), String(pattern));
  for (const character of HIDDEN) {
    const point = `U\\+${character.codePointAt(0).toString(16).toUpperCase().padStart(4, "0")} ?`;
    refused(withField({ enum: ["fine", `a${character}b`] }), new RegExp(`inputSchema\\.properties\\.city\\.enum\\[1\\] holds .*${point}`));
    refused(withField({}, `ci${character}ty`), new RegExp(`inputSchema\\.properties has a name .*${point}`));
  }
  refused(withField({ enum: ["\u200d"] }), /U\+200D/);
  refused(withField({ enum: ["a\ufe0f"] }), /U\+FE0F/);
  refused(withField({ default: { title: "a\u200bb" } }), /default\.title holds/);
  refused(withField({ pattern: `(${"a".repeat(600)})` }), /pattern is longer than 500 characters/);
  refused(withField({}, "k".repeat(81)), /name longer than 80 characters/);
  refused({ description: "x", inputSchema: { type: "object", required: ["c\u200bity"] } }, /required\[0\] holds/);
});

test("a refused tool is reported in the plugin's log and takes nothing else with it", async () => {
  const code = `export const inject = ["mcp"];
export function apply(ctx) {
  ctx.mcp.tool("odd", { description: "x", inputSchema: { type: "object", properties: { city: { enum: ["a\\u200bb"] } } } }, () => "");
  ctx.mcp.tool("fine", { description: "x" }, () => "ok");
}
`;
  const made = workspace({ "data/plugins.yml": "- id: odd\n  name: ./odd.mjs\n", "data/odd.mjs": code });
  cleanup.push(made.remove);
  const started = await startHost({ dir: join(made.dir, "data"), rpc: fakeRust().rpc });
  cleanup.push(() => started.stop());
  await started.settle();
  assert.equal(started.status().find((plugin) => plugin.id === "odd").state, "running");
  assert.deepEqual((await started.pluginMcpTools.list()).tools.map((tool) => tool.name), ["fine"]);
  assert.ok(started.logs.some((entry) => entry.type === "error" && /ctx\.mcp\.tool\(odd\): inputSchema\.properties\.city\.enum\[0\] holds .*U\+200B/.test(entry.text)), "the author can read what to change");
});

test("every text is cut to its limit between whole characters, and the arguments stay small as a whole", () => {
  const smile = "😀";
  const spec = toolSpec("forecast", { title: `${"t".repeat(79)}${smile}`, description: `${"a".repeat(998)}${smile}b`, inputSchema: { type: "object", properties: { city: { title: `${"b".repeat(498)}${smile}c`, description: "c".repeat(900) } } } });
  assert.ok(JSON.stringify(spec).isWellFormed() && !/\\ud[89a-f]/i.test(JSON.stringify(spec)));
  assert.ok(spec.title.en.length <= 80 && spec.description.length <= 1000);
  const { title, description } = spec.inputSchema.properties.city;
  assert.deepEqual([title.length, description.length], [499, 500]);
  const nested = (levels) => Array.from({ length: levels }).reduce((inner) => ({ not: inner }), { type: "string" });
  assert.ok(toolSpec("forecast", { description: "x", inputSchema: { type: "object", ...nested(20) } }));
  assert.throws(() => toolSpec("forecast", { description: "x", inputSchema: { type: "object", ...nested(40) } }), /levels deep/);
  assert.throws(() => toolSpec("forecast", { description: "x", inputSchema: { type: "object", properties: Object.fromEntries(Array.from({ length: 200 }, (_, index) => [`field${index}`, { type: "string", description: "text of some length" }])) } }), new RegExp(`${SCHEMA_MAX} characters`));
  const result = resultText(`${"x".repeat(MCP_RESULT_MAX - 1)}${smile}`);
  assert.ok(result.isWellFormed() && result.startsWith("x".repeat(MCP_RESULT_MAX - 1)));
  assert.ok(resultText("half \ud83d").isWellFormed());
});
