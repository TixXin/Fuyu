import assert from "node:assert/strict";
import { existsSync, mkdirSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { DEV_CONSOLE_FILE } from "../src/host/dev-console.mjs";
import { DevLog, DEV_LOG_DIAGNOSIS, DEV_LOG_DIR, WITHHELD, devLogFile } from "../src/host/dev-log.mjs";
import { dispatchWorkerNotify } from "../src/host/worker-messages.mjs";
import { WorkerSync } from "../src/host/worker-sync.mjs";
import { cleanup, eventually, launch, manifest } from "./peer-harness.mjs";
import { config, workspace } from "./workspace.mjs";

const ID = "@ann/dev";
const host = (word, { broken = false } = {}) => `import { appendFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";
import { defineService } from "@fuyu/plugin-base/services";
const weather = defineService("ann.weather/v1", { methods: { now: true }, events: { changed: true } });
export const inject = ["ann.weather/v1", "activities"];
export async function apply(ctx) {
  mkdirSync(ctx.dataDir, { recursive: true });
  const heard = (text) => appendFileSync(join(ctx.dataDir, "heard.txt"), text + "\\n");
  ${broken ? 'throw new Error("broken on purpose");' : ""}
  await new Promise((resolve) => setTimeout(resolve, 400));
  console.log("${word} is up");
  ctx.logger("dev").warn("careful");
  ctx.services.get(weather).on("changed", (data) => {
    heard("changed " + JSON.stringify(data));
    if (data?.boom) setImmediate(() => { throw new Error("boom in a listener"); });
  });
  ctx.activities.onPress(({ id, button }) => heard("press " + id + " " + button));
}
`;
const WEATHER = `import { defineService } from "@fuyu/plugin-base/services";
const weather = defineService("ann.weather/v1", { methods: { now: true }, events: { changed: true } });
export function apply(ctx) {
  ctx.services.provide(weather, { now: () => ({ temp: 21 }) });
}
`;

const LEAKY = 'export function apply() {\n  throw new Error("cannot open /Users/someone/secret with key sk-live-1234");\n}\n';

const files = (word, options) => ({ "dev/host.mjs": host(word, options), "dev/package.json": manifest(ID) });

async function start() {
  const space = workspace({
    ...files("first"),
    "packages/@ann/weather/package.json": manifest("@ann/weather", { provides: ["ann.weather/v1"] }),
    "packages/@ann/weather/host.mjs": WEATHER,
    "packages/@ann/leaky/package.json": manifest("@ann/leaky"),
    "packages/@ann/leaky/host.mjs": LEAKY,
    "plugins.yml": config([
      { id: `"${ID}"`, name: "./unused.mjs", extra: "  source: dev\n  path: ./dev\n" },
      { id: '"@ann/weather"', name: "./unused.mjs", extra: "  source: market\n" },
      { id: '"@ann/leaky"', name: "./unused.mjs", extra: "  source: market\n" },
    ]),
  });
  cleanup.push(space.remove);
  const main = launch(space.dir, ["--tier", "main", "--watch"]);
  main.onRequest(async () => null);
  await main.next((message) => message.method === "ready");
  const json = (name) => {
    try {
      return JSON.parse(readFileSync(join(space.dir, DEV_LOG_DIR, name), "utf8"));
    } catch {
      return null;
    }
  };
  const records = () => (existsSync(devLogFile(space.dir, ID)) ? readFileSync(devLogFile(space.dir, ID), "utf8").trim().split("\n").map((line) => JSON.parse(line)) : []);
  const states = () => records().filter((record) => record.kind === "status").map((record) => record.state);
  const live = () => json(DEV_LOG_DIAGNOSIS)?.plugins.find((plugin) => plugin.id === ID) ?? null;
  const heard = () => (existsSync(join(space.dir, "data", ID, "heard.txt")) ? readFileSync(join(space.dir, "data", ID, "heard.txt"), "utf8").trim().split("\n") : []);
  const ask = async (body) => {
    const { port, token } = json(DEV_CONSOLE_FILE);
    const answer = await fetch(`http://127.0.0.1:${port}/v1`, { method: "POST", headers: { authorization: `Bearer ${token}`, "content-type": "application/json" }, body: JSON.stringify({ plugin: ID, ...body }) });
    assert.equal(answer.status, 200, await answer.clone().text());
    return answer.json();
  };
  const diagnosis = () => json(DEV_LOG_DIAGNOSIS);
  return { space, records, states, live, diagnosis, heard, ask };
}

test("a development plugin in a worker reports its real state, its output and each reload", async () => {
  const { space, records, states, live, diagnosis } = await start();
  await eventually(() => states().includes("running"), "the running state in the development log");
  await eventually(() => live()?.state === "running", "the running state in the diagnosis");
  assert.ok(!states().includes("worker"), `the log names states, not where the plugin runs: ${states()}`);
  await eventually(() => records().some((record) => record.kind === "log" && record.source === "console" && record.text === "first is up"), "its console output");
  await eventually(() => records().some((record) => record.kind === "log" && record.source === "logger" && record.level === "warn" && record.text.includes("careful")), "its logger output");

  await eventually(() => diagnosis()?.plugins.find((plugin) => plugin.id === "@ann/leaky")?.state === "failed", "the state of the installed plugin that failed");
  assert.ok(!/someone|sk-live/.test(JSON.stringify(diagnosis())), "what an installed plugin said when it failed is not written down");
  assert.equal(diagnosis().plugins.find((plugin) => plugin.id === "@ann/leaky").problems[0].error, WITHHELD);

  const before = records().length;
  space.write(files("second"));
  await eventually(() => records().slice(before).some((record) => record.kind === "status" && record.state === "running"), "the running state after the rebuild");
  const after = records().slice(before);
  const runningAt = after.findIndex((record) => record.kind === "status" && record.state === "running");
  assert.ok(after.slice(0, runningAt).some((record) => record.text === "second is up"), "running is reported once the new build runs, not while the old one still does");

  const rebuilt = records().length;
  space.write(files("third", { broken: true }));
  await eventually(() => records().slice(rebuilt).some((record) => record.kind === "status" && record.state === "failed"), "the failure of a broken build");
  assert.ok(!records().slice(rebuilt).some((record) => record.kind === "status" && record.state === "running"), "a broken build is never reported as running");
  await eventually(() => live()?.state === "failed", "the failure in the diagnosis");
  assert.match(live().problems[0].error, /broken on purpose/, "a development plugin's own failure is");
});

test("emit, press and the list of what a plugin listens to reach a development plugin in a worker", async () => {
  const { states, records, heard, ask } = await start();
  await eventually(() => states().includes("running"), "the plugin");
  const listening = { services: [{ service: "ann.weather/v1", event: "changed", count: 1 }], activities: 1 };
  await eventually(async () => (await ask({ op: "listening" })).services.length > 0, "its listeners");
  assert.deepEqual(await ask({ op: "listening" }), listening);
  assert.deepEqual(await ask({ op: "emit", service: "ann.weather/v1", event: "changed", data: { temp: 3 } }), { delivered: 1, listening });
  assert.deepEqual(await ask({ op: "press", id: "build", button: "stop" }), { delivered: 1, listening });
  await eventually(() => heard().length === 2, "both to arrive");
  assert.deepEqual(heard(), ['changed {"temp":3}', "press build stop"]);
  assert.equal((await ask({ op: "emit", service: "ann.weather/v1", event: "moved" })).delivered, 0);
  await ask({ op: "emit", service: "ann.weather/v1", event: "changed", data: { boom: true } });
  await eventually(() => records().some((record) => record.kind === "error" && record.text.includes("boom in a listener")), "the error in the development log");
});

function fakePool() {
  const statuses = new Map();
  const gone = [];
  const slot = { ...slotState(), assigned: new Set(["@ann/a", "@ann/b"]) };
  const pool = { statuses, timersByPlugin: new Map(), changed: () => {}, serviceHub: { root: { emit: (event, id) => event === "plugin-base/remote-plugin-gone" && gone.push(id) } } };
  const report = (round, plugins) => dispatchWorkerNotify(pool, slot, "worker.state", { round, plugins, timers: {} });
  return { gone, pool, slot, report, sync: new WorkerSync(pool) };
}
const slotState = () => ({ round: 0, builds: new Map(), replacing: new Map(), terminated: false });
const spec = (id, version) => ({ id, entrySpec: { options: { name: `${id}/host.mjs` }, sourceMeta: { version } } });

test("an update tells the rest of the host once that the old plugin has left, however the new one turns out", () => {
  for (const outcome of ["running", "failed"]) {
    const { gone, pool, slot, report, sync } = fakePool();
    sync.startRound(slot, [spec("@ann/a", "1.0.0"), spec("@ann/b", "1.0.0")]);
    report(1, [{ id: "@ann/a", state: "running" }, { id: "@ann/b", state: "running" }]);
    assert.deepEqual(gone, [], "nothing left yet");
    sync.startRound(slot, [spec("@ann/a", "1.1.0"), spec("@ann/b", "1.0.0")]);
    assert.deepEqual(gone, ["@ann/a"]);
    report(1, [{ id: "@ann/a", state: "running" }, { id: "@ann/b", state: "running" }]);
    assert.equal(pool.statuses.has("@ann/a"), false, "the old build's last report does not count");
    report(2, [{ id: "@ann/a", state: outcome }, { id: "@ann/b", state: "running" }]);
    assert.equal(pool.statuses.get("@ann/a").state, outcome);
    assert.deepEqual(gone, ["@ann/a"], outcome);
  }
});

test("a neighbour that never finishes starting does not hold back the state of an updated plugin", async () => {
  const { space, records, states } = await start();
  await eventually(() => states().includes("running"), "the plugin");
  const before = records().length;
  space.write({
    ...files("second"),
    "packages/@ann/stuck/package.json": manifest("@ann/stuck"),
    "packages/@ann/stuck/host.mjs": "export async function apply() {\n  await new Promise(() => {});\n}\n",
    "plugins.yml": `${readFileSync(join(space.dir, "plugins.yml"), "utf8")}${config([{ id: '"@ann/stuck"', name: "./unused.mjs", extra: "  source: market\n" }])}`,
  });
  await eventually(() => records().slice(before).some((record) => record.kind === "status" && record.state === "running"), "the updated plugin", 20_000);
});

test("the development log keeps a development plugin's own words and leaves out those of the installed plugin it waits for", () => {
  const space = workspace({ "plugins.yml": "[]\n" });
  cleanup.push(space.remove);
  const ctx = { loader: { entries: () => [{ options: { id: ID, source: "dev" } }, { options: { id: "@ann/leaky", source: "market" } }] } };
  const log = new DevLog({ dir: space.dir, ctx });
  const secret = "cannot open /Users/someone/secret with key sk-live-1234";
  log.diagnosis([
    { id: ID, state: "waiting", problems: [{ code: "service-provider-failed", level: "error", service: "ann.leaky/v1", provider: "@ann/leaky", reason: secret }, { code: "start-failed", level: "error", error: "my own mistake", detail: "at host.mjs:3" }] },
    { id: "@ann/leaky", state: "failed", problems: [{ code: "start-failed", level: "error", error: secret, detail: secret }] },
  ]);
  const text = readFileSync(devLogFile(space.dir, ID), "utf8");
  assert.ok(!/someone|sk-live/.test(text + readFileSync(join(space.dir, DEV_LOG_DIR, DEV_LOG_DIAGNOSIS), "utf8")));
  assert.deepEqual(JSON.parse(text).problems, [
    { code: "service-provider-failed", level: "error", service: "ann.leaky/v1", provider: "@ann/leaky", reason: WITHHELD },
    { code: "start-failed", level: "error", error: "my own mistake", detail: "at host.mjs:3" },
  ]);
});

test("a diagnosis that could not be written, because something had the file open, is written a moment later", async () => {
  const space = workspace({ "plugins.yml": "[]\n" });
  cleanup.push(space.remove);
  const log = new DevLog({ dir: space.dir, ctx: { loader: { entries: () => [{ options: { id: ID, source: "dev" } }] } } });
  const file = join(space.dir, DEV_LOG_DIR, DEV_LOG_DIAGNOSIS);
  mkdirSync(join(file, "in the way"), { recursive: true });
  log.diagnosis([{ id: ID, state: "failed", problems: [] }]);
  rmSync(file, { recursive: true });
  await eventually(() => existsSync(file) && JSON.parse(readFileSync(file, "utf8")).plugins[0].state === "failed", "the diagnosis");
});
