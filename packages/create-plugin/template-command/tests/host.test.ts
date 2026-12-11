import { assert, createTestHost, test } from "@fuyu/plugin-base/testing";
import { commandsV1 } from "@fuyu/plugin-services";
import type { CommandView, ListView } from "@fuyu/plugin-base";
import { ACTIONS, COMMAND, SAMPLES } from "../src/snippets.ts";

function titles(view: CommandView): string[] {
  assert.equal(view.type, "list");
  return (view as ListView).sections.flatMap((section) => section.items.map((item) => String(item.title)));
}

test("the command opens a list of snippets whose first action copies the text", async (t) => {
  const host = await createTestHost();
  t.after(() => host.stop());
  await host.idle();
  host.expectStatus("running");

  const commands = host.ctx.services.get(commandsV1);
  const { view } = await commands.view({ plugin: host.id, command: COMMAND });
  assert.deepEqual(titles(view), SAMPLES.map((snippet) => snippet.title));
  const [first] = (view as ListView).sections[0]!.items;
  assert.deepEqual(first!.actions![0], { id: "copy", title: { "zh-CN": "复制", en: "Copy" }, primary: true, copy: SAMPLES[0]!.text });
});

test("details push a detail view, and a saved form adds the snippet to the open list", async (t) => {
  const host = await createTestHost();
  t.after(() => host.stop());
  await host.idle();
  const commands = host.ctx.services.get(commandsV1);
  const list = await commands.view({ plugin: host.id, command: COMMAND });
  const item = { id: SAMPLES[1]!.id, section: "all" };

  const details = await commands.action({ plugin: host.id, command: COMMAND, viewId: list.viewId, action: ACTIONS.details, item });
  assert.deepEqual(details.push, { command: COMMAND, args: { id: SAMPLES[1]!.id } });

  const updates: CommandView[] = [];
  commands.on("viewUpdated", (event) => {
    if (event.viewId === list.viewId && "replace" in event.patch) updates.push(event.patch.replace);
  });
  const form = await commands.action({ plugin: host.id, command: COMMAND, viewId: list.viewId, action: ACTIONS.add, item });
  assert.equal(form.push && "view" in form.push ? form.push.view.type : null, "form");
  const formViewId = form.push && "viewId" in form.push ? form.push.viewId! : "";
  const saved = await commands.action({ plugin: host.id, command: COMMAND, viewId: formViewId, action: ACTIONS.save, values: { title: "Home Wi-Fi", text: "fuyu-guest / 2026" } });
  assert.equal(saved.pop, true);
  await host.idle();
  assert.equal(titles(updates.at(-1)!)[0], "Home Wi-Fi");
});
