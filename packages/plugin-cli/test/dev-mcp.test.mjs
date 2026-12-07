import assert from "node:assert/strict";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { PassThrough } from "node:stream";
import { after, before, describe, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { DEV_TOOLS, DIAGNOSIS_DOCS, devMcpServer, findBrowser, run } from "../src/index.mjs";
import { capture, copyFixture, tempDir, writeFiles } from "./helpers.mjs";

const ID = "@someone/fuyu-hello";
const NAMES = ["reload", "logs", "diag", "shots", "call", "emit", "trigger", "data", "reset_data"];

function toolCaller(server) {
  let next = 0;
  return async (name, args = {}) => {
    const answer = await server({ jsonrpc: "2.0", id: ++next, method: "tools/call", params: { name, arguments: args } });
    if (answer.error) return { error: answer.error };
    const [first, ...rest] = answer.result.content;
    let json = null;
    try {
      json = JSON.parse(first.text);
    } catch {}
    return { isError: answer.result.isError === true, text: first.text, json, rest };
  };
}

test("the dev tools are listed once each, say which command they match, and reset_data needs an explicit confirm", async () => {
  const server = devMcpServer({ dir: copyFixture(), dataDir: tempDir() });
  const init = await server({ id: 1, method: "initialize", params: { protocolVersion: "2025-06-18" } });
  assert.equal(init.result.serverInfo.name, "fuyu-plugin-dev");
  assert.deepEqual(init.result.capabilities, { tools: {} });
  assert.match(init.result.instructions, /the Fuyu plugin @someone\/fuyu-hello in .*call reload/);

  const listed = await server({ id: 2, method: "tools/list" });
  assert.deepEqual(listed.result.tools.map((tool) => tool.name), NAMES);
  assert.deepEqual(DEV_TOOLS.map((tool) => tool.name), NAMES);
  for (const tool of listed.result.tools) {
    assert.match(tool.description, /CLI: fuyu-plugin (reload|logs|diag|shots|call|emit|trigger|data)\b/, tool.name);
    assert.equal(tool.inputSchema.type, "object", tool.name);
  }
  const reset = listed.result.tools.find((tool) => tool.name === "reset_data");
  assert.deepEqual(reset.inputSchema.required, ["confirm"]);
  assert.equal(reset.annotations.destructiveHint, true);
  assert.ok(listed.result.tools.filter((tool) => tool.annotations.readOnlyHint).map((tool) => tool.name).every((name) => ["logs", "diag", "data"].includes(name)));

  const call = toolCaller(server);
  assert.equal((await call("nope")).error.code, -32602);
  assert.equal((await call("logs", { lines: 0 })).error.code, -32602);
  assert.equal((await call("logs", { kinds: ["status", "gossip"] })).error.code, -32602);
  assert.equal((await call("trigger", { scenario: "lunch-time" })).error.code, -32602);
  assert.equal((await call("reset_data", {})).error.code, -32602);
  assert.equal((await call("reset_data", { confirm: "yes" })).error.code, -32602);
});

test("a folder without package.json gets a clear error from every tool", async () => {
  const call = toolCaller(devMcpServer({ dir: tempDir("empty"), dataDir: tempDir() }));
  for (const name of NAMES) {
    const answer = await call(name, name === "reset_data" ? { confirm: true } : name === "call" ? { service: "timers/v1", method: "list" } : name === "emit" ? { service: "timers/v1", event: "due" } : {});
    assert.equal(answer.isError, true, name);
    assert.match(answer.text, /no package\.json in .*: start the server in the plugin's folder/, name);
  }
});

test("without a running Fuyu the tools that need it say to start Fuyu, and the ones that read files say the lines are old", async () => {
  const dir = copyFixture();
  const dataDir = tempDir("no-fuyu");
  const call = toolCaller(devMcpServer({ dir, dataDir }));

  const first = await call("reload", { timeoutMs: 1000 });
  assert.equal(first.isError, true);
  assert.match(first.text, /registered @someone\/fuyu-hello in .*plugins\.yml, but no running Fuyu picked it up within 1 s: start Fuyu/);
  assert.ok(existsSync(join(dir, "build", "package", "dist", "host.js")), "it built the plugin first");
  const again = await call("reload", { build: false });
  assert.equal(again.isError, true);
  assert.match(again.text, /^Fuyu is not running \(no live plugin host in .*host\.json\): start Fuyu/);

  assert.match((await call("diag")).text, /^Fuyu is not running, or no development plugin is registered in it .*: start Fuyu and call reload\./);
  for (const [name, args] of [["call", { service: "timers/v1", method: "list" }], ["emit", { service: "timers/v1", event: "due" }], ["trigger", { scenario: "lock" }]]) {
    const answer = await call(name, args);
    assert.equal(answer.isError, true, name);
    assert.match(answer.text, /^Fuyu is not running, or no development plugin is registered in it: start Fuyu and call reload\. \(no running Fuyu answers/, name);
  }

  const listed = await call("trigger");
  assert.equal(listed.isError, false);
  assert.ok(listed.json.scenarios.every((row) => row.listening === null));
  assert.match(listed.json.note, /Fuyu is not running/);
  const logs = await call("logs");
  assert.equal(logs.isError, false);
  assert.match(logs.json.note, /^Fuyu is not running: these lines are from its last run/);
  assert.deepEqual(logs.json.lines, []);
  const data = await call("data");
  assert.equal(data.json.id, ID);
  assert.match(data.json.note, /Fuyu is not running/);
});

test("a build error comes back as the issues with their fixes, not as a reload", async () => {
  const dir = copyFixture("hello", (root) => writeFileSync(join(root, "src", "greeting.ts"), "export function greeting(who: string {\n"));
  const answer = await toolCaller(devMcpServer({ dir, dataDir: tempDir() }))("reload");
  assert.equal(answer.isError, true);
  assert.equal(answer.json.built, false);
  const issue = answer.json.issues.find((item) => item.code === "esbuild");
  assert.ok(issue, answer.text);
  assert.match(issue.text, /greeting\.ts:\d+/);
  assert.match(issue.fix, /bundler \(esbuild\)/);
  assert.match(issue.docs, /errors#esbuild$/);
});

const ISLAND = `export default function apply(ctx: any) {
  ctx.slots.add("island.page/v1", { id: "probe", title: "Probe", component: () => <div data-page>probe</div> });
}
`;

function browser() {
  try {
    return findBrowser();
  } catch {
    return null;
  }
}

test("shots returns the image files and, with inline, the PNGs themselves", async (t) => {
  if (!browser()) return t.skip("no Chrome, Edge or Chromium on this machine");
  const dir = copyFixture("hello", (root) => writeFileSync(join(root, "src", "island.tsx"), ISLAND));
  const answer = await toolCaller(devMcpServer({ dir, dataDir: tempDir() }))("shots", { theme: "dark", locale: "en", size: "narrow", inline: true });
  assert.equal(answer.isError, false, answer.text);
  assert.deepEqual(answer.json.files.map((shot) => [shot.theme, shot.locale, shot.size]), [["dark", "en", "narrow"]]);
  assert.ok(existsSync(answer.json.files[0].file));
  assert.equal(answer.rest.length, 1);
  assert.equal(answer.rest[0].mimeType, "image/png");
  assert.deepEqual([...Buffer.from(answer.rest[0].data, "base64").subarray(1, 4)], [...Buffer.from("PNG")]);
});

test("fuyu-plugin dev-mcp speaks MCP over stdio and writes nothing else to stdout", async () => {
  const dir = copyFixture();
  const input = new PassThrough();
  input.end(
    [
      { jsonrpc: "2.0", id: 1, method: "initialize", params: { protocolVersion: "2025-06-18" } },
      { jsonrpc: "2.0", method: "notifications/initialized" },
      { jsonrpc: "2.0", id: 2, method: "tools/list" },
      { jsonrpc: "2.0", id: 3, method: "tools/call", params: { name: "data", arguments: {} } },
    ]
      .map((message) => JSON.stringify(message))
      .join("\n") + "\n",
  );
  let stdout = "";
  const code = await run(["dev-mcp", dir, "--data-dir", tempDir()], { stdin: input, stdout: { write: (text) => (stdout += text) }, stderr: { write: () => {} }, cwd: tempDir(), env: {} });
  assert.equal(code, 0);
  const answers = stdout.trim().split("\n").map((line) => JSON.parse(line));
  assert.deepEqual(answers.map((answer) => answer.id), [1, 2, 3]);
  assert.equal(answers[1].result.tools.length, NAMES.length);
  assert.equal(JSON.parse(answers[2].result.content[0].text).id, ID);
});

const HOST = `import { Service } from "@fuyu/plugin-base";
import { defineService } from "@fuyu/plugin-base/services";
import { greeting } from "./greeting.ts";

const timers = defineService("timers/v1", { methods: { list: true }, events: { due: true } });
const weather = defineService("ann.weather/v1", { methods: { now: true }, events: { changed: true } });

export default class Hello extends Service {
  static inject = ["clients"];

  constructor(ctx: any) {
    super(ctx, "hello");
    ctx.clients.add("island", new URL("./island.js", import.meta.url).href);
    console.log("started", greeting("mcp", 0));
    ctx.services.get(timers).on("due", (data: any) => console.log("due", data.timer.durationMs));
    ctx.services.get(weather).on("changed", (data: any) => console.log("weather", JSON.stringify(data)));
  }
}
`;

const WEATHER = `import { defineService } from "@fuyu/plugin-base/services";
const weather = defineService("ann.weather/v1", { methods: { now: true, fail: true }, events: { changed: true } });
export const name = "weather";
export function apply(ctx) {
  ctx.services.provide(weather, {
    now: (params, caller) => ({ temp: 21, city: params?.city ?? null, caller: caller.plugin }),
    fail: () => {
      throw Object.assign(new Error("no station"), { code: "not-found" });
    },
  });
}
`;

const WEATHER_MANIFEST = JSON.stringify({
  name: "@ann/weather",
  version: "1.0.0",
  type: "module",
  license: "MIT",
  repository: "github:ann/weather",
  engines: { fuyu: ">=0.5.0" },
  fuyu: { manifest: 1, displayName: { "zh-CN": "天气", en: "Weather" }, description: { "zh-CN": "天气", en: "Weather" }, icon: "icon.png", categories: ["utilities"], host: "dist/host.js", provides: ["ann.weather/v1"] },
});

async function until(check, ms = 8000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    const value = await check();
    if (value) return value;
    await new Promise((done) => setTimeout(done, 50));
  }
  return check();
}

describe("with a running Fuyu", () => {
  let host;
  let data;
  let dir;
  let call;

  before(async () => {
    const root = tempDir("live");
    data = join(root, "data");
    writeFiles(data, { "plugins.yml": `- id: "@ann/weather"\n  source: market\n`, "packages/@ann/weather/package.json": WEATHER_MANIFEST, "packages/@ann/weather/dist/host.js": WEATHER });
    dir = copyFixture("hello", (plugin) => writeFileSync(join(plugin, "src", "host.ts"), HOST));
    host = await startHost({ dir: data, appVersion: "0.6.0", watch: true });
    await host.settle();
    call = toolCaller(devMcpServer({ dir, dataDir: data }));
  });

  after(async () => {
    await host?.stop();
  });

  test("reload registers the plugin and returns once it runs, with what it logged; after an edit it reloads the new build", async () => {
    const first = await call("reload");
    assert.equal(first.isError, false, first.text);
    assert.deepEqual([first.json.state, first.json.settled, first.json.built, first.json.registered], ["running", true, true, true], first.text);
    assert.ok(first.json.lines.some((line) => /info +started hello mcp/.test(line)), first.text);
    assert.match(readFileSync(join(data, "plugins.yml"), "utf8"), /- id: "@someone\/fuyu-hello"\n {2}source: dev\n/);

    const file = join(dir, "src", "greeting.ts");
    writeFileSync(file, readFileSync(file, "utf8").replace("hello ${who", "welcome ${who"));
    const second = await call("reload");
    assert.deepEqual([second.json.state, second.json.settled, second.json.registered], ["running", true, false], second.text);
    assert.ok(second.json.lines.some((line) => /reload +reloaded the new build/.test(line)), second.text);
    assert.ok(second.json.lines.some((line) => /started welcome mcp/.test(line)), second.text);
    assert.ok(!second.json.lines.some((line) => /started hello mcp/.test(line)), "only the lines since this reload");
  });

  test("logs filters by kind, level and time, and returns records as JSON on request", async () => {
    const all = await call("logs", { lines: 500 });
    assert.equal(all.json.note, undefined);
    assert.ok(all.json.lines.some((line) => /started hello mcp/.test(line)) && all.json.lines.some((line) => /started welcome mcp/.test(line)), all.text);
    const reloads = await call("logs", { kinds: ["reload"] });
    assert.ok(reloads.json.lines.length >= 1 && reloads.json.lines.every((line) => /reload +reloaded/.test(line)), reloads.text);
    assert.deepEqual((await call("logs", { kinds: ["log"], since: all.json.now })).json.lines, []);
    assert.deepEqual((await call("logs", { level: "error" })).json.lines, []);
    const [record] = (await call("logs", { json: true, lines: 1 })).json.records;
    assert.equal(typeof record.at, "number");
  });

  test("diag gives the live state and the services the plugin uses", async () => {
    const report = await until(async () => {
      const answer = await call("diag");
      return answer.json?.state === "running" && answer;
    });
    assert.ok(report, "diag reached running");
    assert.equal(report.isError, false, report.text);
    assert.equal(report.json.id, ID);
    assert.equal(report.json.appVersion, "0.6.0");
    assert.ok(Array.isArray(report.json.problems) && Array.isArray(report.json.uses));
  });

  test("call answers as the plugin, emit and trigger reach only its listeners, and trigger lists what it listens to", async () => {
    const answered = await call("call", { service: "ann.weather/v1", method: "now", params: { city: "Lhasa" } });
    assert.deepEqual([answered.isError, answered.json.result], [false, { temp: 21, city: "Lhasa", caller: ID }]);
    const failed = await call("call", { service: "ann.weather/v1", method: "fail" });
    assert.deepEqual([failed.isError, failed.json.ok, failed.json.error.code], [true, false, "not-found"], "a failed call is a tool error, as fuyu-plugin call exits 1");

    const since = Date.now();
    const sent = await call("emit", { service: "ann.weather/v1", event: "changed", data: { temp: 30 } });
    assert.deepEqual([sent.isError, sent.json.delivered], [false, 1]);
    const unheard = await call("emit", { service: "todos/v1", event: "changed" });
    assert.deepEqual([unheard.isError, unheard.json.delivered], [true, 0]);
    assert.match(unheard.json.note, /does not listen to todos\/v1 changed/);
    const unheardScenario = await call("trigger", { scenario: "lock" });
    assert.deepEqual([unheardScenario.isError, unheardScenario.json.delivered], [true, 0]);

    const due = await call("trigger", { scenario: "timer-due", set: { "timer.durationMs": 5000 } });
    assert.deepEqual([due.isError, due.json.delivered, due.json.data.timer.durationMs], [false, 1, 5000]);
    const heard = (await call("logs", { kinds: ["log"], since })).json.lines;
    assert.ok(heard.some((line) => /weather \{"temp":30\}$/.test(line)) && heard.some((line) => /due 5000$/.test(line)), heard.join("\n"));

    const list = (await call("trigger")).json.scenarios;
    assert.equal(list.find((row) => row.scenario === "timer-due").listening, true);
    assert.equal(list.find((row) => row.scenario === "lock").listening, false);
    assert.equal((await call("trigger", { scenario: "timer-due", set: { "__proto__.x": 1 } })).error.code, -32602);
  });

  test("a plugin that fails to start comes back failed, with the error and the problems with fixes and docs", async () => {
    const file = join(dir, "src", "host.ts");
    writeFileSync(file, HOST.replace('console.log("started", greeting("mcp", 0));', 'throw new Error("boom at start " + greeting("mcp", 0));'));
    const failed = await call("reload");
    assert.deepEqual([failed.isError, failed.json.state], [true, "failed"], failed.text);
    assert.ok(failed.json.lines.some((line) => /boom at start/.test(line)), failed.text);
    assert.ok(failed.json.problems.length > 0, failed.text);
    for (const problem of failed.json.problems) assert.deepEqual([typeof problem.message, typeof problem.fix, problem.docs], ["string", "string", DIAGNOSIS_DOCS]);
    const diagnosed = await call("diag");
    assert.deepEqual([diagnosed.isError, diagnosed.json.state], [true, "failed"], diagnosed.text);

    writeFileSync(file, HOST);
    assert.equal((await call("reload")).json.state, "running");
    const cli = capture(dir);
    assert.equal(await run(["reload", "--no-build", "--data-dir", data], cli.io), 0, cli.stdout() + cli.stderr());
    assert.match(cli.stdout(), /^@someone\/fuyu-hello: running after [\d.]+ s$/m);
  });

  test("data shows what Fuyu keeps for the plugin, and reset_data clears it only with confirm", async () => {
    const folder = join(data, "data", "@someone", "fuyu-hello");
    writeFiles(folder, { "notes.txt": "keep me?\n", "config.json": '{"city":"Lhasa"}\n' });
    const shown = (await call("data")).json;
    assert.deepEqual(shown.files.map((item) => item.path), ["config.json", "notes.txt"]);
    assert.deepEqual(shown.settings, { city: "Lhasa" });

    assert.equal((await call("reset_data")).error.code, -32602);
    assert.ok(existsSync(join(folder, "notes.txt")), "nothing deleted without confirm");
    const reset = (await call("reset_data", { confirm: true })).json;
    assert.equal(reset.cleared, folder);
    assert.equal(reset.restarted, true);
    assert.equal(existsSync(join(folder, "notes.txt")), false);
  });
});
