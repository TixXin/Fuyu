import assert from "node:assert/strict";
import { after, test } from "node:test";
import { createElement as h, useEffect, useState } from "react";
import { defineService } from "@fuyu/plugin-base/services";
import { createTestHost, renderSlot } from "@fuyu/plugin-base/testing";
import { workspace } from "./workspace.mjs";

const notesV1 = defineService("ann.notes/v1", { methods: { list: true, add: true }, events: { changed: true } });

function counterPlugin(ctx) {
  function Counter() {
    const [count, setCount] = useState(null);
    const [error, setError] = useState(null);
    const [, setLocale] = useState(ctx.locale.current);
    useEffect(() => ctx.locale.onChange(setLocale), []);
    useEffect(() => {
      void ctx.host.call("count").then(setCount, (failure) => setError(failure.code));
      return () => void off.then?.((dispose) => dispose?.());
    }, []);
    const off = ctx.host.on("count", (value) => setCount(value));
    return h(
      "div",
      { className: "counter" },
      h("output", null, count === null ? "…" : `${ctx.locale.pick({ "zh-CN": "次数", en: "Count" })} ${count}`),
      h("button", { type: "button", onClick: () => void ctx.host.call("bump", { by: 2 }).then(setCount, (failure) => setError(failure.code)) }, "+2"),
      h("button", { type: "button", className: "open", onClick: () => void ctx.island.open("other") }, "open"),
      error ? h("p", { role: "alert" }, error) : null,
    );
  }
  function Other() {
    return h("p", null, "other page");
  }
  ctx.slots.add("island.page/v1", { id: "counter", title: "Counter", component: Counter });
  ctx.slots.add("island.page/v1", { id: "other", title: "Other", component: Other });
}

test("renderSlot draws the first page, answers ctx.host.call from the table, and redraws after a click", async (t) => {
  let count = 1;
  const view = await renderSlot(counterPlugin, { calls: { count: () => count, bump: ({ by }) => (count += by) } });
  t.after(() => view.unmount());
  assert.equal(view.item.id, "counter");
  assert.equal(view.find("output").textContent, "次数 1");
  await view.click(view.getByText("+2"));
  assert.equal(view.find("output").textContent, "次数 3");
  assert.deepEqual(view.calls, [{ method: "count", params: undefined }, { method: "bump", params: { by: 2 } }]);
  await view.emit("count", 9);
  assert.equal(view.find("output").textContent, "次数 9");
  await view.click(".open");
  assert.deepEqual(view.notes, [{ kind: "island.open", page: "other" }]);
  assert.equal(view.container.dataset.slot, "island.page/v1");
});

test("a call the table does not answer fails with a hint, and the language follows setLocale", async (t) => {
  const view = await renderSlot(counterPlugin, { locale: "en", calls: { count: 4 } });
  t.after(() => view.unmount());
  assert.equal(view.find("output").textContent, "Count 4");
  await view.click("button");
  assert.equal(view.find('[role="alert"]').textContent, "no-method");
  await view.setLocale("zh-CN");
  assert.equal(view.find("output").textContent, "次数 4");
});

test("renderSlot picks an item by id, and says what the plugin registered when nothing matches", async (t) => {
  const view = await renderSlot(counterPlugin, { id: "other" });
  t.after(() => view.unmount());
  assert.equal(view.text(), "other page");
  await assert.rejects(renderSlot(counterPlugin, { slot: "island.collapsed/v1" }), /registered nothing in island\.collapsed\/v1; it registered island\.page\/v1 counter, island\.page\/v1 other/);
  await assert.rejects(renderSlot(() => {
    throw new Error("boom");
  }), /island code failed to load: boom/);
});

test("window services come from the fakes given, and their events reach the component", async (t) => {
  const plugin = (ctx) => {
    function Notes() {
      const notes = ctx.services.get(notesV1);
      const [items, setItems] = useState([]);
      useEffect(() => {
        void notes.list().then(setItems);
        const off = notes.on("changed", setItems);
        return () => void off();
      }, []);
      return h("ul", null, items.map((item) => h("li", { key: item }, item)));
    }
    ctx.slots.add("settings.section/v1", { id: "notes", category: "plugins", component: Notes });
  };
  const view = await renderSlot(plugin, { slot: "settings.section/v1", services: [[notesV1, { list: () => ["a"] }]] });
  t.after(() => view.unmount());
  assert.deepEqual(view.findAll("li").map((item) => item.textContent), ["a"]);
  await view.serviceEvent(notesV1, "changed", ["a", "b"]);
  assert.deepEqual(view.findAll("li").map((item) => item.textContent), ["a", "b"]);
});

test("a plugin window view gets its windowId and title as props", async (t) => {
  const plugin = (ctx) => {
    ctx.slots.add("plugin-window.view/v1", { id: "hud", windowId: "hud", title: "HUD", component: ({ windowId, title }) => h("p", null, `${windowId}:${title}`) });
  };
  const view = await renderSlot(plugin, { slot: "plugin-window.view/v1" });
  t.after(() => view.unmount());
  assert.equal(view.text(), "hud:HUD");
});

const HOST = `export const name = "@ann/counter";
export const inject = ["clients"];
export function apply(ctx) {
  let count = 5;
  ctx.clients.handle("count", () => count);
  ctx.clients.handle("bump", ({ by }, caller) => {
    count += by;
    ctx.clients.publish("count", count * 10);
    ctx.clients.publish("window", caller.window);
    return count;
  });
}
`;

const made = workspace({
  "package.json": JSON.stringify({
    name: "@ann/counter",
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: "github:ann/counter",
    engines: { fuyu: ">=0.3.0" },
    fuyu: { manifest: 1, displayName: { "zh-CN": "计数", en: "Counter" }, description: { "zh-CN": "测试用", en: "For tests" }, icon: "icon.png", categories: ["utilities"], host: "dist/host.js", inject: { required: ["clients"] } },
  }),
  "dist/host.js": HOST,
  "icon.png": "",
});
after(() => made.remove());

test("with a test host, the window's calls reach the plugin's host code and what it publishes reaches the window", async (t) => {
  const host = await createTestHost({ plugin: made.dir });
  t.after(() => host.stop());
  const view = await renderSlot(counterPlugin, { host });
  t.after(() => view.unmount());
  assert.equal(view.find("output").textContent, "次数 5");
  await view.click("button");
  assert.equal(view.find("output").textContent, "次数 7", "the answer comes after what the handler published, as over Fuyu's socket");
  assert.equal(host.expectPublished("window"), "island");
  await host.call("bump", { by: 1 });
  await view.idle();
  assert.equal(view.find("output").textContent, "次数 80");
});
