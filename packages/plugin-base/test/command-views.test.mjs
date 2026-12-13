import assert from "node:assert/strict";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { commandsV1 } from "@fuyu/plugin-base/services";
import { checkPatch, checkView } from "../src/host/command-view-check.mjs";
import { until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of [...cleanup].reverse()) await step();
});

function manifest(name, app) {
  return JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: "github:ann/plugin",
    engines: { fuyu: ">=0.5.0" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": "示例", en: "Demo" },
      description: { "zh-CN": "示例描述", en: "Demo description" },
      icon: "icon.svg",
      categories: ["utilities"],
      ...app,
    },
  });
}

const HOST = `
export const name = "views";
export const inject = ["commands"];
export function apply(ctx) {
  const marks = [];
  globalThis.viewMarks = marks;
  ctx.commands.register("marks", () => marks);
  ctx.commands.register("find", () => null);
  ctx.commands.view("find", async ({ query, args, viewId, locale, signal }) => {
    signal.addEventListener("abort", () => marks.push("aborted " + viewId));
    if (query === "broken") return { type: "list", sections: [{ items: [{ id: "a", title: 3 }] }] };
    if (query === "slow") return new Promise(() => {});
    if (args?.detail) return { type: "detail", markdown: "# " + args.detail };
    return {
      type: "list",
      searchBar: { filtering: "plugin" },
      sections: [{ id: "all", items: [{ id: "one", title: { "zh-CN": "一", en: "One" }, subtitle: query + ":" + locale,
        actions: [{ id: "open", title: "Open", primary: true }, { id: "copy", title: "Copy", copy: "x" }] }] }],
    };
  });
  ctx.commands.onAction("find", async ({ item, action, values, viewId }) => {
    marks.push(action + ":" + (item?.id ?? "-"));
    if (action === "open") return { push: { command: "find", args: { detail: item.id } }, message: "ok" };
    if (action === "stream") {
      await ctx.commands.update(viewId, { appendMarkdown: " more" });
      return {};
    }
    if (action === "bad") return { replace: { type: "grid", sections: [{ items: [{ id: "g" }] }] } };
    if (action === "submit") return { pop: true, copy: values.name };
  });
}
`;

async function openHost() {
  const made = workspace({
    "data/plugins.yml": '- id: "@ann/views"\n  source: market\n',
    "data/packages/@ann/views/package.json": manifest("@ann/views", {
      host: "host.mjs",
      inject: { required: ["commands"] },
      commands: [
        { id: "find", title: { "zh-CN": "查找", en: "Find" }, mode: "view", fallback: true, keywords: ["bookmark", "书签"] },
        { id: "marks", title: { "zh-CN": "记录", en: "Marks" } },
      ],
      fileHandlers: [{ id: "mark-images", title: { "zh-CN": "记录图片", en: "Mark images" }, extensions: ["png", "jpg"], command: "marks", multiple: true }],
    }),
    "data/packages/@ann/views/icon.svg": "<svg/>",
    "data/packages/@ann/views/host.mjs": HOST,
  });
  cleanup.push(made.remove);
  const host = await startHost({ dir: join(made.dir, "data") });
  cleanup.push(() => host.stop());
  await host.settle();
  let client;
  await host.ctx.plugin({
    name: "inspector",
    apply(ctx) {
      client = ctx.services.get(commandsV1);
    },
  });
  return { host, client };
}

test("commands/v1 lists view commands with mode, fallback and keywords", async () => {
  const { client } = await openHost();
  const items = (await client.list()).items;
  const find = items.find((item) => item.id === "find");
  const marks = items.find((item) => item.id === "marks");
  assert.equal(find.mode, "view");
  assert.equal(find.fallback, true);
  assert.deepEqual(find.keywords, ["bookmark", "书签"]);
  assert.equal(marks.mode, "run");
  assert.equal(marks.fallback, undefined);
});

test("commands/v1 lists the file handlers of the command they run", async () => {
  const { client } = await openHost();
  const items = (await client.list()).items;
  assert.deepEqual(items.find((item) => item.id === "marks").fileHandlers, [{ id: "mark-images", title: { "zh-CN": "记录图片", en: "Mark images" }, extensions: ["png", "jpg"], multiple: true }]);
  assert.equal(items.find((item) => item.id === "find").fileHandlers, undefined);
});

test("a view opens, refreshes in place, runs actions, streams patches and closes", async () => {
  const { client } = await openHost();
  const opened = await client.view({ plugin: "@ann/views", command: "find", query: "hi", locale: "en" });
  assert.equal(opened.view.type, "list");
  assert.equal(opened.view.sections[0].items[0].subtitle, "hi:en");

  const again = await client.view({ plugin: "@ann/views", command: "find", query: "yo", viewId: opened.viewId });
  assert.equal(again.viewId, opened.viewId, "a refresh keeps the same level");
  assert.equal(again.view.sections[0].items[0].subtitle, "yo:zh-CN");

  const pushed = await client.action({ plugin: "@ann/views", command: "find", viewId: opened.viewId, action: "open", item: { id: "one", section: "all" } });
  assert.deepEqual(pushed, { push: { command: "find", args: { detail: "one" } }, message: "ok" });

  const detail = await client.view({ plugin: "@ann/views", command: "find", args: { detail: "one" } });
  assert.equal(detail.view.markdown, "# one");
  assert.notEqual(detail.viewId, opened.viewId);

  const patches = [];
  client.on("viewUpdated", (event) => patches.push(event));
  assert.deepEqual(await client.action({ plugin: "@ann/views", command: "find", viewId: detail.viewId, action: "stream" }), {});
  assert.ok(await until(() => patches.length === 1));
  assert.deepEqual(patches[0], { viewId: detail.viewId, patch: { appendMarkdown: " more" } });

  const submitted = await client.action({ plugin: "@ann/views", command: "find", viewId: detail.viewId, action: "submit", values: { name: "Ann" } });
  assert.deepEqual(submitted, { pop: true, copy: "Ann" });

  assert.deepEqual(await client.closeView({ viewId: detail.viewId }), { closed: true });
  assert.deepEqual(await client.closeView({ viewId: detail.viewId }), { closed: false });
  await assert.rejects(client.action({ plugin: "@ann/views", command: "find", viewId: detail.viewId, action: "open" }), { code: "not-found" });
  const marks = await client.run({ plugin: "@ann/views", command: "marks" });
  assert.ok(marks.includes(`aborted ${detail.viewId}`), "closing a level aborts its provider's signal");
  assert.ok(marks.includes("open:one"));
});

test("bad data, run commands and unknown views fail with the protocol's codes", async () => {
  const { client } = await openHost();
  await assert.rejects(client.view({ plugin: "@ann/views", command: "find", query: "broken" }), (error) => {
    assert.equal(error.code, "bad-view");
    assert.equal(error.data.path, "view.sections[0].items[0].title");
    return true;
  });
  await assert.rejects(client.view({ plugin: "@ann/views", command: "marks" }), { code: "not-view" });
  await assert.rejects(client.view({ plugin: "@ann/views", command: "nope" }), { code: "not-found" });
  await assert.rejects(client.view({ plugin: "@ann/views", command: "find", viewId: "view-gone" }), { code: "not-found" });
  const opened = await client.view({ plugin: "@ann/views", command: "find", query: "" });
  await assert.rejects(client.action({ plugin: "@ann/views", command: "find", viewId: opened.viewId, action: "bad" }), (error) => {
    assert.equal(error.code, "bad-view");
    assert.equal(error.data.path, "result.replace.sections[0].items[0].content");
    return true;
  });
});

test("command-view check accepts fuyu-view/v1 documents, patches and rejects unsafe urls", () => {
  const doc = {
    protocol: "fuyu-view/v1",
    id: "weather",
    title: { "zh-CN": "天气", en: "Weather" },
    block: {
      type: "stack",
      direction: "vertical",
      children: [
        { type: "metric", value: "24°C", label: "Shanghai", tone: "accent" },
        { type: "controls", items: [{ kind: "button", id: "r", label: "Refresh", action: { id: "refresh", title: "Refresh", dispatch: { kind: "command", command: "refresh" } } }] },
      ],
    },
  };
  assert.deepEqual(checkView(doc), doc);

  const detail = { protocol: "fuyu-view/v1", title: "Log", block: { type: "detail", markdown: "hello" } };
  const patched = checkPatch(detail, { appendMarkdown: " world" });
  assert.equal(patched.view.block.markdown, "hello world");

  assert.throws(
    () =>
      checkView({
        protocol: "fuyu-view/v1",
        block: {
          type: "metric",
          value: "1",
          label: "Bad",
          actions: [{ id: "x", title: "X", dispatch: { kind: "openUrl", url: "javascript:alert(1)" } }],
        },
      }),
    { code: "bad-view" },
  );
});
