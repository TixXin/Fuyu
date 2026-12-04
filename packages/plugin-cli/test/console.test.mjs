import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import * as services from "../../plugin-services/src/index.mjs";
import { consoleFile } from "../src/console/client.mjs";
import { SCENARIOS, scenarioEvent } from "../src/console/scenarios.mjs";
import { run } from "../src/index.mjs";
import { capture, tempDir, writeFiles } from "./helpers.mjs";

function manifest(name, app = {}) {
  return JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: "github:ann/plugin",
    engines: { fuyu: ">=0.5.0" },
    fuyu: { manifest: 1, displayName: { "zh-CN": "示例", en: "Example" }, description: { "zh-CN": "示例插件", en: "An example plugin" }, icon: "icon.png", categories: ["utilities"], host: "dist/host.js", ...app },
  });
}

const DEFINE = `import { defineService } from "@fuyu/plugin-base/services";
const weather = defineService("ann.weather/v1", { methods: { now: true, fail: true }, events: { changed: true } });
const timers = defineService("timers/v1", { methods: { list: true }, events: { changed: true, due: true } });
const hear = (kind) => (data) => (globalThis.cliHeard ??= []).push([kind, data]);
`;

const DEV = `${DEFINE}export const name = "dev";
export const inject = ["ann.weather/v1"];
export async function apply(ctx) {
  ctx.services.get(weather).on("changed", hear("changed"));
  ctx.services.get(timers).on("due", hear("due"));
  ctx.activities.onPress(hear("press"));
  await ctx.services.get(weather).now({ city: "Hangzhou" });
}
`;

const WEATHER = `${DEFINE}export const name = "weather";
export function apply(ctx) {
  ctx.services.provide(weather, {
    now: (params, caller) => ({ temp: 21, city: params?.city ?? null, caller: caller.plugin }),
    fail: () => {
      throw Object.assign(new Error("no station"), { code: "not-found" });
    },
  });
  ctx.services.get(weather).on("changed", hear("market changed"));
}
`;

let host;
let root;
let data;
let dev;

async function until(check, ms = 8000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (check()) return true;
    await new Promise((done) => setTimeout(done, 25));
  }
  return check();
}

before(async () => {
  root = tempDir("console");
  data = join(root, "data");
  dev = join(root, "dev");
  writeFiles(root, {
    "data/plugins.yml": `- id: "@ann/dev"\n  source: dev\n  path: ../dev\n- id: "@ann/weather"\n  source: market\n`,
    "dev/package.json": manifest("@ann/dev"),
    "dev/dist/host.js": DEV,
    "data/packages/@ann/weather/package.json": manifest("@ann/weather", { provides: ["ann.weather/v1"] }),
    "data/packages/@ann/weather/dist/host.js": WEATHER,
  });
  globalThis.cliHeard = [];
  host = await startHost({ dir: data, appVersion: "0.6.0", watch: true });
  await host.settle();
  assert.ok(await until(() => existsSync(consoleFile(data))), "the host opened its console");
});

after(async () => {
  await host?.stop();
});

async function cli(args, cwd = dev) {
  const io = capture(cwd);
  const code = await run([...args, "--data-dir", data], io.io);
  return { code, stdout: io.stdout(), stderr: io.stderr() };
}

test("call prints what the service answered the development plugin, and the error code when it fails", async () => {
  const answered = await cli(["call", "ann.weather/v1.now", "--json", '{"city":"Lhasa"}']);
  assert.equal(answered.code, 0, answered.stderr);
  assert.deepEqual(JSON.parse(answered.stdout), { temp: 21, city: "Lhasa", caller: "@ann/dev" });
  assert.match(answered.stderr, /^ann\.weather\/v1\.now answered @ann\/dev in [\d.]+ ms$/m);

  const failed = await cli(["call", "ann.weather/v1.fail"]);
  assert.equal(failed.code, 1);
  assert.match(failed.stderr, /ann\.weather\/v1\.fail failed after [\d.]+ ms: not-found: no station/);
  const raw = await cli(["call", "ann.weather/v1.fail", "--raw"]);
  assert.equal(JSON.parse(raw.stdout).error.code, "not-found");

  assert.equal((await cli(["call", "weather"])).code, 2, "a name without a method is a usage error");
  assert.equal((await cli(["call", "ann.weather/v1.now", "--json", "{city"])).code, 2);
});

test("call, emit and trigger refuse a plugin that is not under development", async () => {
  const heard = globalThis.cliHeard.length;
  for (const args of [["call", "ann.weather/v1.now"], ["emit", "ann.weather/v1.changed"], ["trigger", "activity-press"]]) {
    const refused = await cli([...args, "--plugin", "@ann/weather"]);
    assert.equal(refused.code, 1, args[0]);
    assert.match(refused.stderr, /@ann\/weather is not a development plugin \(source: dev\)/, args[0]);
  }
  assert.equal(globalThis.cliHeard.length, heard, "nothing reached any plugin");
});

test("emit sends a service event only to the development plugin's host code, and names what it listens to when it does not", async () => {
  globalThis.cliHeard = [];
  const sent = await cli(["emit", "ann.weather/v1.changed", "--data", '{"temp":30}']);
  assert.equal(sent.code, 0, sent.stderr);
  assert.match(sent.stdout, /^sent ann\.weather\/v1 changed to @ann\/dev \(1 listener\)$/m);
  assert.deepEqual(globalThis.cliHeard, [["changed", { temp: 30 }]], "the market plugin listening to the same event heard nothing");

  const unheard = await cli(["emit", "todos/v1.changed"]);
  assert.equal(unheard.code, 1);
  assert.match(unheard.stderr, /does not listen to todos\/v1 changed in its host code, so nothing was sent; it listens to: ann\.weather\/v1 changed, timers\/v1 due, ctx\.activities\.onPress/);
});

test("trigger sends an event Fuyu sends with sample data, --set changes a field, and --list marks what the plugin listens to", async () => {
  globalThis.cliHeard = [];
  const due = await cli(["trigger", "timer-due", "--set", "timer.durationMs=5000", "--set", "timer.label=tea"]);
  assert.equal(due.code, 0, due.stderr);
  assert.match(due.stderr, /warning: timer\.label is not a field of timer-due's data; it was added/);
  const [[kind, event]] = globalThis.cliHeard;
  assert.equal(kind, "due");
  assert.deepEqual({ ...event.timer, label: event.timer.label }, { id: "t1", kind: "countdown", durationMs: 5000, elapsedMs: 300_000, runningSince: null, alerted: true, owner: "@ann/dev", label: "tea" });

  const pressed = await cli(["trigger", "activity-press", "--set", "button=retry"]);
  assert.equal(pressed.code, 0, pressed.stderr);
  assert.deepEqual(globalThis.cliHeard.at(-1), ["press", { id: "sync", button: "retry" }]);

  assert.equal((await cli(["trigger", "lock"])).code, 1, "the plugin does not listen to system-context/v1 lock");
  assert.equal((await cli(["trigger", "lunch-time"])).code, 2);

  const list = await cli(["trigger", "--list"]);
  assert.match(list.stdout, /^\* timer-due +timers\/v1 due +/m);
  assert.match(list.stdout, /^\* activity-press +ctx\.activities\.onPress +/m);
  assert.match(list.stdout, /^ {2}lock +system-context\/v1 lock +/m);
});

test("logs --calls shows the plugin's service calls with the caller, plain logs leave them out", async () => {
  await cli(["call", "ann.weather/v1.now", "--json", '{"city":"Lhasa"}']);
  const shown = await cli(["logs", "--calls", "--lines", "0"]);
  assert.match(shown.stdout, /call +ann\.weather\/v1\.now \{"city":"Hangzhou"\} -> [\d.]+ ms$/m);
  assert.match(shown.stdout, /call +\(console\) ann\.weather\/v1\.now \{"city":"Lhasa"\} -> [\d.]+ ms$/m);
  assert.match(shown.stderr, /call +\(console\) ann\.weather\/v1\.fail -> failed after [\d.]+ ms: not-found: no station$/m);

  const plain = await cli(["logs", "--lines", "0"]);
  assert.doesNotMatch(plain.stdout + plain.stderr, /\bcall\b/);
  const json = await cli(["logs", "--json", "--lines", "0"]);
  assert.ok(json.stdout.split("\n").filter(Boolean).every((line) => JSON.parse(line).kind !== "call"));
  const last = await cli(["logs", "--lines", "1"]);
  const lines = (last.stdout + last.stderr).split("\n").filter(Boolean);
  assert.equal(lines.length, 1, "--lines counts the records it shows, not the hidden calls");
  assert.doesNotMatch(lines[0], /\bcall\b/);
});

test("every trigger scenario is an event a Fuyu service declares, with JSON data", () => {
  const byName = new Map(Object.values(services).filter((value) => value?.name && value.events).map((definition) => [definition.name, definition]));
  for (const [name, scenario] of Object.entries(SCENARIOS)) {
    const event = scenarioEvent(name, { plugin: "@ann/dev", now: 0 });
    assert.deepEqual(JSON.parse(JSON.stringify(event.data)), event.data, name);
    if (scenario.press) {
      assert.deepEqual(Object.keys(event.data).sort(), ["button", "id"], name);
      continue;
    }
    assert.ok(Object.hasOwn(byName.get(scenario.service)?.events ?? {}, scenario.event), `${name}: ${scenario.service} declares ${scenario.event}`);
  }
});

test("without a running Fuyu the console commands say what to start", async () => {
  const io = capture(dev);
  assert.equal(await run(["call", "ann.weather/v1.now", "--data-dir", tempDir("nobody")], io.io), 1);
  assert.match(io.stderr(), /no running Fuyu answers in .*console\.json: start Fuyu and run fuyu-plugin dev/);
});
