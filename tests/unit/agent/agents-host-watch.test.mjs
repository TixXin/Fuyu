import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { agentsV1 } from "@fuyu/plugin-services";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(check, ms = 2000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (check()) return true;
    await sleep(10);
  }
  return check();
}

async function hostWithSlowWatch(slow) {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const rust = { watching: false, asked: [], handled: [], lastSeq: 0 };
  const cancelled = new Set();
  const answers = {
    "agents.sessions": () => ({ sessions: [], others: [] }),
    "agents.watch": async ({ watching, seq }, id) => {
      rust.asked.push({ watching, seq });
      if (watching === slow) await sleep(80);
      if (cancelled.has(id)) return undefined;
      rust.handled.push(watching);
      if (Number.isSafeInteger(seq) && seq <= rust.lastSeq) return { watching: rust.watching };
      if (Number.isSafeInteger(seq)) rust.lastSeq = seq;
      rust.watching = watching;
      return { watching: rust.watching };
    },
  };
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    if (message.method === "cancel") return void cancelled.add(message.params?.id);
    if (message.id === undefined) return;
    const answer = answers[message.method];
    if (!answer) return write({ id: message.id, error: { code: "no-method", message: `Rust has no method ${message.method}` } });
    const result = await answer(message.params, message.id);
    if (result !== undefined) write({ id: message.id, result });
  });
  const dir = mkdtempSync(join(tmpdir(), "agents-host-watch-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const host = await startHost({ dir, builtins: BUILTINS, rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }) });
  cleanup.push(() => host.stop());
  await host.settle();
  const subscribe = () =>
    host.ctx.plugin({
      name: "desk-pet",
      apply(ctx) {
        ctx.services.get(agentsV1).on("changed", () => {});
      },
    });
  return { host, rust, subscribe };
}

const increasing = (asked) => asked.every(({ seq }, index) => Number.isSafeInteger(seq) && (index === 0 || seq > asked[index - 1].seq));

test("a quick unsubscribe overtaken by the slow watch start still leaves Rust not watching", async () => {
  const { rust, subscribe } = await hostWithSlowWatch(true);
  const pet = await subscribe();
  await sleep(10);
  await pet.dispose();
  assert.ok(await until(() => rust.handled.length >= 2));
  await sleep(120);
  assert.deepEqual(rust.handled, [false, true], "Rust's worker threads finish the stop before the slow start");
  assert.equal(rust.watching, false, "the overtaken start must not leave Rust watching with no subscriber");
  assert.ok(increasing(rust.asked), `every agents.watch carries a growing seq: ${JSON.stringify(rust.asked)}`);
});

test("stopping the agents plugin while a watch start is on its way still leaves Rust not watching, and starting it again watches", async () => {
  const { host, rust, subscribe } = await hostWithSlowWatch(true);
  await subscribe();
  await sleep(10);
  const agents = () => [...host.ctx.loader.entries()].find((candidate) => candidate.options.id === "agents");
  agents().update({ disabled: true });
  assert.ok(await until(() => rust.handled.includes(false)));
  await sleep(120);
  assert.equal(rust.watching, false);

  agents().update({ disabled: false });
  assert.ok(await until(() => rust.watching === true));
  assert.ok(increasing(rust.asked), `seq keeps growing across a restart of the agents plugin: ${JSON.stringify(rust.asked)}`);
});

test("stopping the agents plugin right after the last subscriber leaves still stops Rust watching", async () => {
  const { host, rust, subscribe } = await hostWithSlowWatch(false);
  const pet = await subscribe();
  assert.ok(await until(() => rust.watching === true));
  await pet.dispose();
  [...host.ctx.loader.entries()].find((candidate) => candidate.options.id === "agents").update({ disabled: true });
  assert.ok(await until(() => rust.handled.includes(false)));
  await sleep(120);
  assert.equal(rust.watching, false, `the cancelled stop must be sent again while unloading: ${JSON.stringify(rust.asked)}`);
});
