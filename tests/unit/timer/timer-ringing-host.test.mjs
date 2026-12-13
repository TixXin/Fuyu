import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "@fuyu/plugin-base/host";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

async function until(check, ms = 5000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline && !check()) await new Promise((resolve) => setTimeout(resolve, 10));
  return check();
}

async function open(saved) {
  const dir = mkdtempSync(join(tmpdir(), "timer-ringing-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  if (saved) {
    mkdirSync(join(dir, "data", "timer"), { recursive: true });
    writeFileSync(join(dir, "data", "timer", "timers.json"), JSON.stringify(saved));
  }
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const told = [];
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", (line) => {
    const { id, method, params } = JSON.parse(line);
    if (method === "timers.ringing") told.push(params);
    if (id !== undefined) write({ id, result: null });
  });
  const host = await startHost({ dir, builtins: BUILTINS, rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }) });
  cleanup.push(() => host.stop());
  await host.settle();
  const call = (method, params) => host.serviceHub.windowCall("service.call", { service: "timers/v1", method, params }, "main");
  return { told, call, act: (id, action) => write({ method: "event", params: { name: "timers.acted", data: { id, action } } }) };
}

test("the kernel hears a countdown ring once, and when it stops ringing", async () => {
  const { told, call } = await open();
  const { timer } = await call("start", { kind: "countdown", durationMs: 1000 });
  assert.ok(await until(() => told.length > 0));
  assert.deepEqual(told, [{ timers: [{ id: timer.id, durationMs: 1000 }], fresh: true }]);
  await call("start", { kind: "stopwatch" });
  assert.equal(told.length, 1);
  await call("dismissRinging", null);
  assert.ok(await until(() => told.length > 1));
  assert.deepEqual(told[1], { timers: [], fresh: false });
});

test("a system notification can add five minutes or close the timer without a page", async () => {
  const { told, call, act } = await open();
  const { timer } = await call("start", { kind: "countdown", durationMs: 1000 });
  assert.ok(await until(() => told.length === 1));
  act(timer.id, "snooze");
  assert.ok(await until(() => told.length === 2));
  const [extended] = (await call("list", null)).timers;
  assert.deepEqual([extended.id, extended.alerted], [timer.id, false]);
  act(timer.id, "dismiss");
  await new Promise((resolve) => setTimeout(resolve, 50));
  assert.equal((await call("list", null)).timers.length, 1);
});

test("a countdown that ran out while Fuyu was closed is shown without a sound", async () => {
  const { told } = await open({
    version: 1,
    timers: [{ id: "old", kind: "countdown", durationMs: 60_000, elapsedMs: 0, runningSince: Date.now() - 3_600_000, alerted: false }],
  });
  assert.ok(await until(() => told.length > 0));
  assert.deepEqual(told.map(({ timers, fresh }) => [timers.map(({ id }) => id), fresh]), [[["old"], false]]);
});
