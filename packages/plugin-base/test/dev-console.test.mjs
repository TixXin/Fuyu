import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, readFileSync, statSync } from "node:fs";
import inspector from "node:inspector";
import { dirname, join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { CALLS_PER_SECOND, recordCalls, summarize } from "../src/host/dev-calls.mjs";
import { DEV_CONSOLE_FILE } from "../src/host/dev-console.mjs";
import { DEV_LOG_DIAGNOSIS, DEV_LOG_DIR, devLogFile } from "../src/host/dev-log.mjs";
import { until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function manifest(name, extra = {}) {
  return JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: "github:ann/plugin",
    engines: { fuyu: ">=0.5.0" },
    fuyu: { manifest: 1, displayName: { "zh-CN": "示例", en: "Example" }, description: { "zh-CN": "示例插件", en: "An example plugin" }, icon: "icon.png", categories: ["utilities"], host: "dist/host.js", ...extra },
  });
}

const WEATHER = `import { defineService } from "@fuyu/plugin-base/services";
export const weather = defineService("ann.weather/v1", { methods: { now: true }, events: { changed: true } });
`;

const DEV_HOST = `${WEATHER}export const name = "dev";
export const inject = ["ann.weather/v1"];
export async function apply(ctx) {
  const client = ctx.services.get(weather);
  client.on("changed", (data) => (globalThis.consoleHeard ??= []).push(["dev", data]));
  ctx.activities.onPress((event) => (globalThis.consoleHeard ??= []).push(["dev press", event]));
  await client.now({ city: "Hangzhou", token: "sk-live-1234" });
}
`;

const MARKET_HOST = `${WEATHER}export const name = "weather";
export function apply(ctx) {
  ctx.services.provide(weather, { now: (params, caller) => ({ temp: 21, caller: caller.plugin }) });
  ctx.services.get(weather).on("changed", (data) => (globalThis.consoleHeard ??= []).push(["market", data]));
}
`;

async function open({ watch = true } = {}) {
  globalThis.consoleHeard = [];
  const made = workspace({
    "data/plugins.yml": `- id: "@ann/dev"\n  source: dev\n  path: ../dev\n- id: "@ann/weather"\n  source: market\n`,
    "dev/package.json": manifest("@ann/dev"),
    "dev/dist/host.js": DEV_HOST,
    "data/packages/@ann/weather/package.json": manifest("@ann/weather", { provides: ["ann.weather/v1"] }),
    "data/packages/@ann/weather/dist/host.js": MARKET_HOST,
  });
  cleanup.push(made.remove);
  const data = join(made.dir, "data");
  const host = await startHost({ dir: data, watch });
  let stopped = false;
  const stop = async () => {
    if (!stopped) await host.stop();
    stopped = true;
  };
  cleanup.push(stop);
  await host.settle();
  return { host, data, made, stop, file: join(data, DEV_LOG_DIR, DEV_CONSOLE_FILE) };
}

function readConsole(file) {
  try {
    return JSON.parse(readFileSync(file, "utf8"));
  } catch {
    return null;
  }
}

async function ask(info, body, { token = info.token, host = `127.0.0.1:${info.port}` } = {}) {
  const { request } = await import("node:http");
  return new Promise((resolve, reject) => {
    const req = request({ host: "127.0.0.1", port: info.port, path: "/v1", method: "POST", headers: { host, authorization: `Bearer ${token}`, "content-type": "application/json" } }, (res) => {
      let text = "";
      res.on("data", (chunk) => (text += chunk));
      res.on("end", () => resolve({ status: res.statusCode, body: JSON.parse(text) }));
    });
    req.on("error", reject);
    req.end(JSON.stringify(body));
  });
}

test("the console opens for a development plugin with a token only its owner can read, refuses strangers, and goes away with the host", async () => {
  const { file, stop } = await open();
  assert.ok(await until(() => readConsole(file)?.port > 0), "the host wrote console.json");
  const info = readConsole(file);
  assert.equal(info.pid, process.pid);
  assert.match(info.token, /^[0-9a-f]{64}$/);
  if (process.platform !== "win32") {
    assert.equal(statSync(file).mode & 0o777, 0o600);
    assert.equal(statSync(dirname(file)).mode & 0o777, 0o700);
  }
  const call = { op: "call", plugin: "@ann/dev", service: "ann.weather/v1", method: "now" };
  assert.equal((await ask(info, call, { token: "0".repeat(64) })).status, 401);
  assert.equal((await ask(info, call, { host: `localhost:${info.port}` })).status, 403, "another Host header is refused, so a rebound web page cannot reach it");
  for (const body of [call, { op: "emit", plugin: "@ann/weather", service: "ann.weather/v1", event: "changed", data: {} }, { op: "press", plugin: "@ann/weather", id: "a", button: "b" }]) {
    const answer = await ask(info, { ...body, plugin: "@ann/weather" });
    assert.equal(answer.status, 403, body.op);
    assert.equal(answer.body.error.code, "not-dev", body.op);
  }
  assert.deepEqual(globalThis.consoleHeard, []);
  await stop();
  assert.equal(existsSync(file), false, "console.json is removed when the host stops");
});

test("a host that does not watch its plugins (the test host) opens no console", async () => {
  const { data, file } = await open({ watch: false });
  assert.ok(await until(() => existsSync(join(data, DEV_LOG_DIR, DEV_LOG_DIAGNOSIS))), "the host wrote its diagnosis, so the console would be up by now");
  assert.equal(existsSync(file), false);
});

test("call answers as the development plugin, emit and press reach only that plugin's listeners", async () => {
  const { file } = await open();
  assert.ok(await until(() => readConsole(file)?.port > 0));
  const info = readConsole(file);

  const called = await ask(info, { op: "call", plugin: "@ann/dev", service: "ann.weather/v1", method: "now", params: { city: "Lhasa" } });
  assert.equal(called.status, 200);
  assert.deepEqual(called.body.result, { temp: 21, caller: "@ann/dev" });
  assert.equal(called.body.ok, true);
  const missing = await ask(info, { op: "call", plugin: "@ann/dev", service: "ann.weather/v1", method: "tomorrow" });
  assert.deepEqual([missing.status, missing.body.ok, missing.body.error.code], [200, false, "no-method"]);

  const emitted = await ask(info, { op: "emit", plugin: "@ann/dev", service: "ann.weather/v1", event: "changed", data: { temp: 30 } });
  assert.equal(emitted.body.delivered, 1);
  assert.deepEqual(globalThis.consoleHeard, [["dev", { temp: 30 }]], "the market plugin listening to the same event hears nothing");
  const quiet = await ask(info, { op: "emit", plugin: "@ann/dev", service: "ann.weather/v1", event: "gone", data: {} });
  assert.equal(quiet.body.delivered, 0);
  assert.deepEqual(quiet.body.listening, { services: [{ service: "ann.weather/v1", event: "changed", count: 1 }], activities: 1 });

  const pressed = await ask(info, { op: "press", plugin: "@ann/dev", id: "sync", button: "stop" });
  assert.equal(pressed.body.delivered, 1);
  assert.deepEqual(globalThis.consoleHeard.at(-1), ["dev press", { id: "sync", button: "stop" }]);
});

test("the development log records the plugin's service calls with a summary of the parameters", async () => {
  const { data, file } = await open();
  assert.ok(await until(() => readConsole(file)?.port > 0));
  await ask(readConsole(file), { op: "call", plugin: "@ann/dev", service: "ann.weather/v1", method: "now", params: { city: "Lhasa" } });
  const calls = () =>
    readFileSync(devLogFile(data, "@ann/dev"), "utf8")
      .split("\n")
      .filter(Boolean)
      .map((line) => JSON.parse(line))
      .filter((record) => record.kind === "call");
  assert.ok(await until(() => calls().length === 2));
  const [own, console] = calls();
  assert.deepEqual({ ...own, at: 0, ms: 0 }, { at: 0, ms: 0, kind: "call", level: "debug", service: "ann.weather/v1", method: "now", ok: true, params: '{"city":"Hangzhou","token":"<12 chars>"}' });
  assert.equal(console.from, "console");
  assert.equal(existsSync(devLogFile(data, "@ann/weather")), false, "the market plugin that answered gets no log");
});

function fakeHub() {
  const services = {
    providers: new Map([["ann.weather/v1", { plugin: "@ann/dev" }]]),
    builtins: new Map([["timers/v1", { plugin: "host" }]]),
    invoke: (name, method) => (method === "fail" ? Promise.reject(Object.assign(new Error("no luck"), { code: "timeout" })) : Promise.resolve({ ok: true })),
  };
  const written = [];
  const devLog = { devIds: () => ["@ann/dev"], write: (id, record) => written.push([id, record]) };
  return { services, devLog, written };
}

test("call records name who called and what failed, keep secrets out, and stop at a rate the log can take", async () => {
  const { services, devLog, written } = fakeHub();
  let now = 1000;
  const restore = recordCalls(services, devLog, { now: () => now });
  await services.invoke("ann.weather/v1", "now", { city: "x" }, { plugin: "@bob/other" });
  await services.invoke("ann.weather/v1", "now", undefined, { window: "settings" });
  await services.invoke("timers/v1", "fail", { kind: "countdown" }, { plugin: "@ann/dev" }).catch(() => {});
  await services.invoke("timers/v1", "list", undefined, { plugin: "@bob/other" });
  assert.deepEqual(
    written.map(([id, record]) => [id, record.service, record.method, record.from ?? null, record.ok, record.code ?? null]),
    [
      ["@ann/dev", "ann.weather/v1", "now", "@bob/other", true, null],
      ["@ann/dev", "ann.weather/v1", "now", "window settings", true, null],
      ["@ann/dev", "timers/v1", "fail", null, false, "timeout"],
    ],
    "calls between other plugins and Fuyu are not recorded",
  );
  assert.equal(written[2][1].level, "warn");

  written.length = 0;
  now = 5000;
  for (let index = 0; index < CALLS_PER_SECOND + 5; index += 1) await services.invoke("timers/v1", "list", undefined, { plugin: "@ann/dev" });
  assert.equal(written.length, CALLS_PER_SECOND);
  now = 6000;
  await services.invoke("timers/v1", "list", undefined, { plugin: "@ann/dev" });
  assert.equal(written.at(-1)[1].skipped, 5);
  restore();
  assert.equal(services.invoke.name, "invoke");
});

test("parameter summaries cut long text and hide what looks like a secret", () => {
  assert.equal(summarize("todos/v1", undefined), undefined);
  assert.equal(summarize("todos/v1", { title: "x".repeat(50), password: "hunter2" }), `{"title":"${"x".repeat(40)}…(50 chars)","password":"<7 chars>"}`);
  assert.equal(summarize("secrets/v1", { name: "api", value: "abc" }), '{"name":"<3 chars>","value":"<3 chars>"}');
  assert.equal(summarize("todos/v1", { list: [1, 2, 3, 4, 5] }), '{"list":[1,2,3,"…2 more"]}');
  assert.ok(summarize("todos/v1", { text: "y".repeat(39), more: Array.from({ length: 8 }, (_, index) => ({ index, text: "z".repeat(39) })) }).length <= 201);
});

test("inspect opens the Node inspector on loopback through the authenticated dev console and is idempotent", async () => {
  const { file } = await open();
  assert.ok(await until(() => readConsole(file)?.port > 0));
  const info = readConsole(file);
  const wasOpen = Boolean(inspector.url());
  try {
    const unauthorized = await ask(info, { op: "inspect", port: 0 }, { token: "0".repeat(64) });
    assert.equal(unauthorized.status, 401);
    const badPlugin = await ask(info, { op: "inspect", plugin: "@ann/weather", port: 0 });
    assert.equal(badPlugin.status, 403);
    assert.equal(badPlugin.body.error.code, "not-dev");
    const badPort = await ask(info, { op: "inspect", port: 99999 });
    assert.equal(badPort.status, 400);

    const first = await ask(info, { op: "inspect", port: 0 });
    assert.equal(first.status, 200);
    assert.equal(first.body.pid, process.pid);
    assert.equal(first.body.node, process.versions.node);
    assert.ok(Number.isInteger(first.body.port) && first.body.port > 0);
    assert.match(first.body.url, /^ws:\/\/127\.0\.0\.1:\d+\//);

    const second = await ask(info, { op: "inspect", port: 0 });
    assert.equal(second.status, 200);
    assert.equal(second.body.alreadyOpen, true);
    assert.equal(second.body.port, first.body.port);
    assert.equal(second.body.url, first.body.url);
  } finally {
    if (!wasOpen && inspector.url()) inspector.close();
  }
});

const HAS_PERMISSION_AUDIT = process.allowedNodeEnvironmentFlags.has("--permission-audit");

test("a host launched with --permission-audit and --allow-inspector opens the inspector while still auditing access", { skip: !HAS_PERMISSION_AUDIT && "this Node has no --permission-audit" }, async () => {
  const probe = `
    import dc from "node:diagnostics_channel";
    import { existsSync } from "node:fs";
    import inspector from "node:inspector";
    let seen = 0;
    dc.subscribe("node:permission-model:fs", () => { seen += 1; });
    const readable = existsSync(process.execPath);
    inspector.open(0, "127.0.0.1", false);
    const url = inspector.url();
    inspector.close();
    console.log(JSON.stringify({ readable, seen, url }));
  `;
  const result = await new Promise((resolve, reject) => {
    const child = spawn(process.execPath, ["--permission-audit", "--allow-inspector", "--input-type=module", "-e", probe], { stdio: ["ignore", "pipe", "pipe"] });
    let stdout = "";
    let stderr = "";
    child.stdout.on("data", (chunk) => (stdout += chunk));
    child.stderr.on("data", (chunk) => (stderr += chunk));
    child.on("error", reject);
    child.on("exit", (code) => resolve({ code, stdout, stderr }));
  });
  assert.equal(result.code, 0, result.stderr);
  const parsed = JSON.parse(result.stdout.trim());
  assert.equal(parsed.readable, true);
  assert.ok(parsed.seen > 0, "permission-audit channels still fire");
  assert.match(parsed.url, /^ws:\/\/127\.0\.0\.1:\d+\//);
});

test("inspect reports a clear restart hint when launched with --permission-audit without --allow-inspector", { skip: !HAS_PERMISSION_AUDIT && "this Node has no --permission-audit" }, async () => {
  const made = workspace({});
  cleanup.push(made.remove);
  const probe = `
    import { DevConsole } from ${JSON.stringify(new URL("../src/host/dev-console.mjs", import.meta.url).href)};
    const consoleHost = new DevConsole({
      dir: ${JSON.stringify(join(made.dir, "no-inspector"))},
      devLog: { devIds: () => ["@ann/dev"], isDev: (id) => id === "@ann/dev" },
      services: { root: {}, listening: new Map(), invoke: async () => null },
    });
    try {
      consoleHost.inspect({ port: 0 });
      console.log(JSON.stringify({ ok: true }));
    } catch (error) {
      console.log(JSON.stringify({ ok: false, code: error.code, status: error.status, message: error.message }));
    }
  `;
  const result = await new Promise((resolve, reject) => {
    const child = spawn(process.execPath, ["--permission-audit", "--input-type=module", "-e", probe], { stdio: ["ignore", "pipe", "pipe"] });
    let stdout = "";
    let stderr = "";
    child.stdout.on("data", (chunk) => (stdout += chunk));
    child.stderr.on("data", (chunk) => (stderr += chunk));
    child.on("error", reject);
    child.on("exit", (code) => resolve({ code, stdout, stderr }));
  });
  assert.equal(result.code, 0, result.stderr);
  assert.doesNotMatch(result.stderr, /PERM0004/);
  const parsed = JSON.parse(result.stdout.trim());
  assert.equal(parsed.ok, false);
  assert.equal(parsed.code, "inspector-unavailable");
  assert.equal(parsed.status, 409);
  assert.match(parsed.message, /--allow-inspector/);
  assert.match(parsed.message, /FUYU_PLUGIN_INSPECT=1/);
});
