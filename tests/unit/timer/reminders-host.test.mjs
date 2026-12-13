import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { ISLAND_REQUEST_EVENT, startHost } from "@fuyu/plugin-base/host";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const SERVICES = import.meta.resolve("@fuyu/plugin-services");

const CALLER = `import { remindersV1 } from ${JSON.stringify(SERVICES)};
export const name = "reminder-caller";
export const inject = ["reminders/v1"];
export function apply(ctx) {
  globalThis.reminderCaller = ctx.services.get(remindersV1);
}
`;

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

async function openHost() {
  const dir = mkdtempSync(join(tmpdir(), "reminders-host-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "caller.mjs"), CALLER);
  writeFileSync(join(dir, "plugins.yml"), "- id: reminder-caller\n  name: ./caller.mjs\n");
  globalThis.reminderCaller = null;
  const host = await startHost({ dir, builtins: BUILTINS });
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
