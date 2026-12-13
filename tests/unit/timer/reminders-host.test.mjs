import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { ISLAND_REQUEST_EVENT, startHost } from "@fuyu/plugin-base/host";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const SERVICES = import.meta.resolve("@fuyu/plugin-services");

const CALLER = `import { remindersV1 } from ${JSON.stringify(SERVICES)};
export const name = "reminder-caller";
export const inject = ["reminders/v1"];
export function apply(ctx) {
  globalThis.reminderCaller = ctx.services.get(remindersV1);
}
`;

function fakeRust(push) {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  createInterface({ input: fromHost }).on("line", (line) => {
    const { id, method, params } = JSON.parse(line);
    if (id === undefined) return;
    const answer = method === "reminders.push" ? push(params) : { error: { code: "no-method", message: method } };
    toHost.write(`${JSON.stringify({ jsonrpc: "2.0", id, ...answer })}\n`);
  });
  return connect({ input: toHost, write: (text) => fromHost.write(text) });
}

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

async function openHost(rpc) {
  const dir = mkdtempSync(join(tmpdir(), "reminders-host-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "caller.mjs"), CALLER);
  writeFileSync(join(dir, "plugins.yml"), "- id: reminder-caller\n  name: ./caller.mjs\n");
  globalThis.reminderCaller = null;
  const host = await startHost({ dir, builtins: BUILTINS, ...(rpc ? { rpc } : {}) });
  cleanup.push(() => host.stop());
  await host.settle();
  return host;
}

test("the timer builtin provides reminders/v1 on the host and forwards reminders to the island", async () => {
  const host = await openHost();
  assert.ok(host.services().some((service) => service.name === "reminders/v1" && service.plugin === "timer"));
  assert.ok(globalThis.reminderCaller !== null);
  const reminders = globalThis.reminderCaller;

  await assert.rejects(reminders.push({ id: "", source: "x", icon: "bell", title: "Bad" }), { code: "bad-params" });
  await assert.rejects(reminders.push({ id: "r1", source: "x", icon: "rocket", title: "Bad" }), { code: "bad-params" });
  await assert.rejects(reminders.push(null), { code: "bad-params" });

  assert.deepEqual(
    await reminders.push({ id: "r0", source: "demo.break", icon: "water", title: "Drink water", detail: "250ml" }),
    { shown: false },
  );

  const published = [];
  host.islandControl.attachWindows({
    connected: () => ["island"],
    publish: (name, data) => {
      published.push([name, data]);
      if (name === ISLAND_REQUEST_EVENT) host.islandControl.settle({ id: data.id, value: true }, "island");
    },
  });

  const shown = await reminders.push({
    id: "r1",
    source: "demo.break",
    icon: "stand",
    title: "Stand up",
    detail: "Stretch for a minute",
    snoozable: true,
  });
  assert.deepEqual(shown, { shown: true });
  assert.equal(published.length, 1);
  assert.equal(published[0][0], ISLAND_REQUEST_EVENT);
  assert.deepEqual(published[0][1].notice, {
    source: "demo.break",
    pluginId: "reminder-caller",
    title: "Stand up",
    body: "Stretch for a minute",
    actions: ["snooze"],
  });
});

test("with the island closed the kernel shows the reminder and the island is not asked", async () => {
  const asked = [];
  let answer = { result: { route: "system", shown: true } };
  const host = await openHost(fakeRust((params) => {
    asked.push(params);
    return answer;
  }));
  const published = [];
  host.islandControl.attachWindows({ connected: () => ["island"], publish: (...event) => published.push(event) });
  const reminder = { id: "r1", source: "demo.break", icon: "stand", title: "Stand up", snoozable: true };

  assert.deepEqual(await globalThis.reminderCaller.push(reminder), { shown: true });
  assert.deepEqual(asked, [{ pluginId: "reminder-caller", reminder }]);

  answer = { result: { route: "system", shown: false } };
  assert.deepEqual(await globalThis.reminderCaller.push(reminder), { shown: false });

  answer = { error: { code: "rate-limited", message: "too many" } };
  await assert.rejects(globalThis.reminderCaller.push(reminder), { code: "rate-limited" });
  assert.deepEqual(published, []);
});
