import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { askV1, commandsV1 } from "@fuyu/plugin-services";
import { MAX_OPEN_TEXT } from "../../../src/desktop/ui/features/ask/host/index.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(check, ms = 2000) {
  const deadline = Date.now() + ms;
  while (!check() && Date.now() < deadline) await sleep(10);
  return check();
}

test("the ask plugin opens the island from its shortcut or from another plugin, with the question it is handed", async () => {
  const dir = mkdtempSync(join(tmpdir(), "ask-host-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const host = await startHost({ dir, builtins: BUILTINS });
  cleanup.push(() => host.stop());
  await host.settle();
  let ask;
  let commands;
  await host.ctx.plugin({
    name: "caller",
    apply: (ctx) => {
      ask = ctx.services.get(askV1);
      commands = ctx.services.get(commandsV1);
    },
  });

  const opened = [];
  ask.on("open", (event) => void opened.push(event));
  let listed = null;
  for (let tries = 0; tries < 100 && !listed; tries += 1) {
    listed = (await commands.list({})).items.find((item) => item.pluginId === "ask" && item.id === "open") ?? null;
    if (!listed) await sleep(10);
  }
  assert.equal(listed?.defaultKeybinding, "Alt+Shift+A");
  await commands.run({ plugin: "ask", command: "open" });
  assert.ok(await until(() => opened.length === 1));
  assert.deepEqual(opened[0], { text: "" });

  assert.deepEqual(await ask.open({ text: "解释一下这段" }), { opened: true });
  assert.deepEqual(await ask.open({}), { opened: true });
  assert.deepEqual(await ask.open({ text: "长".repeat(MAX_OPEN_TEXT + 5) }), { opened: true });
  assert.ok(await until(() => opened.length === 4));
  assert.deepEqual(opened.slice(1, 3), [{ text: "解释一下这段" }, { text: "" }]);
  assert.equal(opened[3].text.length, MAX_OPEN_TEXT);
  await assert.rejects(ask.open({ text: 42 }), { code: "bad-params" });

  const askHooks = () =>
    Object.entries(host.ctx.events._hooks)
      .filter(([name]) => name.startsWith("service:"))
      .flatMap(([, list]) => list)
      .filter((hook) => hook.ctx?.[Symbol.for("cordis.entry")]?.options?.id === "ask").length;
  [...host.ctx.loader.entries()].find((entry) => entry.options.id === "ask").update({ disabled: true });
  assert.ok(await until(() => askHooks() === 0), "ask left a service listener behind");
  const afterOff = await commands.list({});
  assert.ok(!afterOff.items.some((item) => item.pluginId === "ask"), "the shortcut goes away with the plugin");
});
