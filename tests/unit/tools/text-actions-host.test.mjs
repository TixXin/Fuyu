import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { commandsV1, searchV1, textActionsV1 } from "@fuyu/plugin-services";
import { MAX_TEXT } from "../../../src/desktop/ui/features/text-actions/host/index.mjs";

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

test("the selection bar opens with the text its shortcut captured and lists and runs plugin actions meant for it", async () => {
  const dir = mkdtempSync(join(tmpdir(), "text-actions-host-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const host = await startHost({ dir, builtins: BUILTINS });
  cleanup.push(() => host.stop());
  await host.settle();
  let textActions;
  let commands;
  let search;
  await host.ctx.plugin({
    name: "caller",
    apply: (ctx) => {
      textActions = ctx.services.get(textActionsV1);
      commands = ctx.services.get(commandsV1);
      search = ctx.services.get(searchV1);
    },
  });

  const opened = [];
  textActions.on("open", (event) => void opened.push(event));
  let listed = null;
  for (let tries = 0; tries < 100 && !listed; tries += 1) {
    listed = (await commands.list({})).items.find((item) => item.pluginId === "text-actions" && item.id === "open") ?? null;
    if (!listed) await sleep(10);
  }
  assert.equal(listed?.defaultKeybinding, "Alt+Shift+S");
  await commands.run({ plugin: "text-actions", command: "open", args: { text: "selected words" } });
  await commands.run({ plugin: "text-actions", command: "open" });
  await commands.run({ plugin: "text-actions", command: "open", args: { text: "", unsaved: true } });
  assert.deepEqual(await textActions.open({ text: "长".repeat(MAX_TEXT + 5) }), { opened: true });
  assert.ok(await until(() => opened.length === 4));
  assert.deepEqual(opened.slice(0, 3), [{ text: "selected words" }, { text: "" }, { text: "", unsaved: true }]);
  assert.equal(opened[3].text.length, MAX_TEXT);
  await assert.rejects(textActions.open({ text: 7 }), { code: "bad-params" });

  const ran = [];
  const sub = host.ctx.plugin({
    name: "shouter",
    inject: ["clipboard.actions"],
    apply(ctx) {
      ctx.clipboardActions.register({ id: "clip-only", label: { zh: "只在剪贴板", en: "Clipboard only" }, run: () => "no" });
      ctx.clipboardActions.register({
        id: "shout",
        label: { zh: "喊出来", en: "Shout" },
        note: { zh: "全部大写", en: "All caps" },
        surfaces: ["selection"],
        match: (item) => item.kind === "text" && /[a-z]/.test(item.text ?? ""),
        run: (context) => {
          ran.push(context);
          return context.item.text.toUpperCase();
        },
      });
      ctx.clipboardActions.register({ id: "quiet", label: { zh: "记下", en: "Note" }, surfaces: ["clipboard", "selection"], run: () => undefined });
      ctx.clipboardActions.register({ id: "broken", label: { zh: "会坏", en: "Breaks" }, surfaces: ["selection"], run: () => { throw new Error("boom"); } });
    },
  });
  await host.settle();

  const { actions } = await textActions.actions({ text: "hello", locale: "en" });
  assert.deepEqual(actions.map((action) => action.id), ["broken", "quiet", "shout"]);
  assert.deepEqual(actions.find((action) => action.id === "shout"), { id: "shout", label: "Shout", note: "All caps", icon: "wand" });
  assert.deepEqual((await textActions.actions({ text: "你好" })).actions.map((action) => action.id), ["broken", "quiet"]);
  assert.equal((await textActions.actions({ text: "你好" })).actions[0].label, "会坏");

  assert.deepEqual(await textActions.run({ id: "shout", text: "hello", locale: "en" }), { text: "HELLO" });
  assert.equal(ran[0].surface, "selection");
  assert.equal(ran[0].locale, "en");
  assert.equal(ran[0].item.text, "hello");
  assert.deepEqual(await textActions.run({ id: "quiet", text: "hello" }), { text: null });
  await assert.rejects(textActions.run({ id: "clip-only", text: "hello" }), { code: "not-found" });
  await assert.rejects(textActions.run({ id: "shout", text: "你好" }), { code: "not-found" });
  await assert.rejects(textActions.run({ id: "broken", text: "hello" }), { code: "failed", message: "boom" });
  await assert.rejects(textActions.run({ text: "hello" }), { code: "bad-params" });
  await assert.rejects(textActions.actions({}), { code: "bad-params" });

  sub.dispose();
  await host.settle();
  assert.deepEqual((await textActions.actions({ text: "hello" })).actions, []);

  const searched = [];
  search.on("open", (event) => void searched.push(event));
  assert.deepEqual(await search.open({ query: "  what\n is  RAG " }), { opened: true });
  assert.deepEqual(await search.open(), { opened: true });
  assert.ok(await until(() => searched.length === 2));
  assert.deepEqual(searched, [{ query: "what is RAG" }, { query: "" }]);
  await assert.rejects(search.open({ query: 3 }), { code: "bad-params" });
});
