import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { DEV_CONSOLE_FILE } from "../src/host/dev-console.mjs";
import { DEV_LOG_DIAGNOSIS, DEV_LOG_DIR, devLogFile } from "../src/host/dev-log.mjs";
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

const files = (word, options) => ({ "dev/host.mjs": host(word, options), "dev/package.json": manifest(ID) });

async function start() {
  const space = workspace({
    ...files("first"),
    "packages/@ann/weather/package.json": manifest("@ann/weather", { provides: ["ann.weather/v1"] }),
    "packages/@ann/weather/host.mjs": WEATHER,
    "plugins.yml": config([
      { id: `"${ID}"`, name: "./unused.mjs", extra: "  source: dev\n  path: ./dev\n" },
      { id: '"@ann/weather"', name: "./unused.mjs", extra: "  source: market\n" },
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
  return { space, records, states, live, heard, ask };
}

test("a development plugin in a worker reports its real state, its output and each reload", async () => {
  const { space, records, states, live } = await start();
  await eventually(() => states().includes("running"), "the running state in the development log");
  await eventually(() => live()?.state === "running", "the running state in the diagnosis");
  assert.ok(!states().includes("worker"), `the log names states, not where the plugin runs: ${states()}`);
  await eventually(() => records().some((record) => record.kind === "log" && record.source === "console" && record.text === "first is up"), "its console output");
  await eventually(() => records().some((record) => record.kind === "log" && record.source === "logger" && record.level === "warn" && record.text.includes("careful")), "its logger output");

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
