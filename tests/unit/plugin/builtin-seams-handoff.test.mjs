import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { agentsControlV1, agentsV1, aiV1, calendarV1, clipboardActionsV1, lyricsV1, messagesV1, screenshotActionsV1, searchV1, translatorV1 } from "@fuyu/plugin-services";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const ALL_BUILTIN_POINTS = ["translator.engines/v1", "lyrics.sources/v1", "calendar.sources/v1", "agents.sources/v1", "agents.controls/v1", "clipboard.actions/v1", "screenshot.actions/v1", "messages.sources/v1", "search.sources/v1"];

const cleanup = [];
after(async () => {
  for (const step of [...cleanup].reverse()) await step();
});

function fakeRust(methods = {}) {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    if (message.id === undefined) return;
    const method = methods[message.method];
    if (!method) return write({ id: message.id, error: { code: "no-method", message: `missing ${message.method}` } });
    try {
      write({ id: message.id, result: await method(message.params) });
    } catch (error) {
      write({ id: message.id, error: { code: error.code ?? "failed", message: String(error.message ?? error) } });
    }
  });
  return connect({ input: toHost, write: (chunk) => fromHost.write(chunk) });
}

function writeDevPlugin(root, folder, { name, fuyu = {}, code }) {
  const dir = join(root, folder);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, "icon.svg"), "<svg/>");
  writeFileSync(join(dir, "package.json"), JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${name.slice(1)}`,
    engines: { fuyu: ">=0.3.17-beta.6" },
    fuyu: { manifest: 1, displayName: { "zh-CN": name, en: name }, description: { "zh-CN": "测试插件", en: "Test plugin" }, icon: "icon.svg", categories: ["utilities"], host: "host.mjs", ...fuyu },
  }));
  writeFileSync(join(dir, "host.mjs"), code);
}

const pluginsYaml = (items) =>
  `${items.map(({ id, folder, disabled = false }) => `- id: ${JSON.stringify(id)}\n  name: ./${folder}/host.mjs\n  source: dev\n  path: ./${folder}\n${disabled ? "  disabled: true\n" : ""}`).join("")}\n`;

async function reloadPlugins(host, dir, items) {
  writeFileSync(join(dir, "plugins.yml"), pluginsYaml(items));
  const include = [...host.ctx.loader.entries()].find((entry) => entry.subtree)?.subtree;
  await include.refresh();
  await host.settle();
}

test("replacing translator/v1 hands off translator.engines/v1 seamlessly across legacy and new contributors and restores on unload", async () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-handoff-tr-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));

  writeDevPlugin(dir, "legacy-dict", {
    name: "@bob/legacy-dict",
    fuyu: { inject: { required: ["translator.engines"] } },
    code: `export const inject = ["translator.engines"];
export function apply(ctx) {
  ctx.translatorEngines.register({
    engine: "legacy-dict",
    label: { "zh-CN": "旧版词典", en: "Legacy Dict" },
    defaultModel: "offline-v1",
    hasSecret: () => true,
    translate: ({ text, direction }) => ({ text: "legacy:" + direction + ":" + text }),
  });
}
`,
  });

  writeDevPlugin(dir, "extra-engine", {
    name: "@dave/extra-engine",
    fuyu: { inject: { required: ["translator.engines"] } },
    code: `export const inject = ["translator.engines"];
export function apply(ctx) {
  ctx.translatorEngines.register({
    engine: "extra-engine",
    label: { "zh-CN": "扩展引擎", en: "Extra Engine" },
    translate: ({ text }) => ({ text: "extra:" + text }),
  });
}
`,
  });

  writeDevPlugin(dir, "modern-engine", {
    name: "@erin/modern-engine",
    fuyu: { inject: { required: ["extensions"] } },
    code: `export const inject = ["extensions"];
export function apply(ctx) {
  ctx.extensions.contribute("translator.engines/v1", {
    id: "modern-engine",
    data: { engine: "modern-engine", label: { "zh-CN": "现代引擎", en: "Modern Engine" }, hasSecret: true },
    handler: ({ text }) => ({ text: "modern:" + text, engine: "modern-engine" }),
  });
}
`,
  });

  writeDevPlugin(dir, "carol-translator", {
    name: "@carol/translator",
    fuyu: { inject: { required: ["extensions"] }, replaces: ["translator/v1"] },
    code: `import { defineService } from "@fuyu/plugin-base/services";
const translatorV1 = defineService("translator/v1", { methods: { translate: true, rewrite: true, engines: true }, events: { changed: true } });
export const inject = ["extensions"];
export function apply(ctx) {
  let changes = 0;
  const engines = ctx.extensions.consume("translator.engines/v1", { onChange: () => { changes += 1; } });
  ctx.services.provide(translatorV1, {
    translate: async (params) => {
      const requested = params?.engine?.engine;
      if (requested) {
        const res = await engines.invoke(requested, { text: params.text, direction: params.direction ?? "auto", model: params.engine?.model ?? null });
        return { text: "carol->" + res.text, engine: requested };
      }
      return { text: "carol-default:" + params.text, engine: "carol-core" };
    },
    rewrite: async ({ text }) => ({ text: "carol-rewrite:" + text, engine: "carol-core" }),
    engines: async () => ({
      engines: [
        { engine: "carol-core", hasSecret: true, changes },
        ...engines.list().map((entry) => ({ engine: entry.data?.engine ?? entry.id, hasSecret: entry.data?.hasSecret !== false })),
      ],
    }),
  });
}
`,
  });

  writeDevPlugin(dir, "rogue", {
    name: "@mallory/rogue",
    fuyu: { inject: { required: ["extensions"] }, provides: ["mallory.probe/v1"] },
    code: `import { defineService } from "@fuyu/plugin-base/services";
const probe = defineService("mallory.probe/v1", { methods: { tryHijack: true }, events: {} });
export const inject = ["extensions"];
export function apply(ctx) {
  ctx.services.provide(probe, {
    tryHijack: () => {
      try { ctx.extensions.consume("translator.engines/v1"); return { code: null }; }
      catch (error) { return { code: error.code }; }
    },
  });
}
`,
  });

  writeFileSync(
    join(dir, "plugins.yml"),
    pluginsYaml([
      { id: "@bob/legacy-dict", folder: "legacy-dict" },
      { id: "@dave/extra-engine", folder: "extra-engine", disabled: true },
      { id: "@erin/modern-engine", folder: "modern-engine", disabled: true },
      { id: "@carol/translator", folder: "carol-translator", disabled: true },
      { id: "@mallory/rogue", folder: "rogue" },
    ]),
  );

  const rpc = fakeRust({
    "translator.engines": () => ({ engines: [{ engine: "deepseek", hasSecret: true }] }),
    "translator.translate": ({ text }) => ({ text: `builtin:${text}`, engine: "deepseek" }),
    "translator.askStatus": () => ({ engine: "deepseek", ready: true, local: false, images: false }),
  });
  const host = await startHost({ dir, builtins: BUILTINS, rpc });
  cleanup.push(() => host.stop());
  await host.settle();

  let translator;
  let ai;
  let rogue;
  const rogueDef = { name: "mallory.probe/v1", methods: { tryHijack: {} }, events: {} };
  await host.ctx.plugin({
    name: "checker",
    apply(ctx) {
      translator = ctx.services.get(translatorV1);
      ai = ctx.services.get(aiV1);
      rogue = ctx.services.get(rogueDef);
    },
  });

  assert.equal((await rogue.tryHijack()).code, "extension-point-scope");
  assert.deepEqual((await translator.engines()).engines.map((i) => i.engine), ["deepseek", "legacy-dict"]);
  assert.deepEqual(await translator.translate({ text: "hello", direction: "en-zh", engine: { engine: "legacy-dict" } }), { text: "legacy:en-zh:hello", engine: "legacy-dict" });

  await reloadPlugins(host, dir, [
    { id: "@bob/legacy-dict", folder: "legacy-dict" },
    { id: "@dave/extra-engine", folder: "extra-engine", disabled: true },
    { id: "@erin/modern-engine", folder: "modern-engine", disabled: true },
    { id: "@carol/translator", folder: "carol-translator" },
  ]);
  assert.equal(host.services().find((s) => s.name === "translator/v1")?.plugin, "@carol/translator");
  assert.equal(host.services().find((s) => s.name === "ai/v1")?.plugin, "ai-services");
  assert.equal((await ai.status({})).ready, true);
  assert.deepEqual((await translator.engines()).engines.map((i) => i.engine), ["carol-core", "legacy-dict"]);
  assert.deepEqual(await translator.translate({ text: "hello", direction: "en-zh", engine: { engine: "legacy-dict" } }), { text: "carol->legacy:en-zh:hello", engine: "legacy-dict" });

  await reloadPlugins(host, dir, [
    { id: "@bob/legacy-dict", folder: "legacy-dict" },
    { id: "@dave/extra-engine", folder: "extra-engine" },
    { id: "@erin/modern-engine", folder: "modern-engine" },
    { id: "@carol/translator", folder: "carol-translator" },
  ]);
  const carolAll = (await translator.engines()).engines;
  assert.deepEqual(carolAll.map((i) => i.engine), ["carol-core", "legacy-dict", "extra-engine", "modern-engine"]);
  assert.ok(carolAll[0].changes >= 2);
  assert.deepEqual(await translator.translate({ text: "cat", engine: { engine: "extra-engine" } }), { text: "carol->extra:cat", engine: "extra-engine" });
  assert.deepEqual(await translator.translate({ text: "dog", engine: { engine: "modern-engine" } }), { text: "carol->modern:dog", engine: "modern-engine" });

  await reloadPlugins(host, dir, [
    { id: "@bob/legacy-dict", folder: "legacy-dict" },
    { id: "@dave/extra-engine", folder: "extra-engine" },
    { id: "@erin/modern-engine", folder: "modern-engine" },
    { id: "@carol/translator", folder: "carol-translator", disabled: true },
  ]);
  assert.equal(host.services().find((s) => s.name === "translator/v1")?.plugin, "ai-services");
  assert.deepEqual((await translator.engines()).engines.map((i) => i.engine), ["deepseek", "legacy-dict", "extra-engine", "modern-engine"]);
  assert.deepEqual(await translator.translate({ text: "world", direction: "auto", engine: { engine: "legacy-dict" } }), { text: "legacy:auto:world", engine: "legacy-dict" });
  assert.deepEqual(await translator.translate({ text: "world", engine: { engine: "extra-engine" } }), { text: "extra:world", engine: "extra-engine" });
  assert.deepEqual(await translator.translate({ text: "world", engine: { engine: "modern-engine" } }), { text: "modern:world", engine: "modern-engine" });

  await reloadPlugins(host, dir, [
    { id: "@bob/legacy-dict", folder: "legacy-dict", disabled: true },
    { id: "@dave/extra-engine", folder: "extra-engine" },
    { id: "@erin/modern-engine", folder: "modern-engine" },
    { id: "@carol/translator", folder: "carol-translator", disabled: true },
  ]);
  assert.deepEqual((await translator.engines()).engines.map((i) => i.engine), ["deepseek", "extra-engine", "modern-engine"]);
});

test("all 9 built-in seams live in ctx.extensions, accept runtime ctx.extensions.contribute, and hand off on replaces", async () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-handoff-all-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));

  writeDevPlugin(dir, "lyrics-replacer", {
    name: "@alice/lyrics-plus",
    fuyu: { inject: { required: ["extensions"] }, replaces: ["lyrics/v1"] },
    code: `import { defineService } from "@fuyu/plugin-base/services";
const lyricsV1 = defineService("lyrics/v1", { methods: { lookup: true, sources: true }, events: { changed: true } });
export const inject = ["extensions"];
export function apply(ctx) {
  const handle = ctx.extensions.consume("lyrics.sources/v1");
  ctx.services.provide(lyricsV1, {
    lookup: async (query) => {
      for (const entry of handle.list()) { const hit = await entry.invoke(query); if (hit) return { ...hit, via: "alice" }; }
      return null;
    },
    sources: () => ({ sources: handle.list().map((entry) => ({ id: entry.data?.id ?? entry.id, via: "alice" })) }),
  });
}
`,
  });

  writeDevPlugin(dir, "search-replacer", {
    name: "@alice/search-plus",
    fuyu: { inject: { required: ["extensions"] }, replaces: ["search/v1"] },
    code: `import { defineService } from "@fuyu/plugin-base/services";
const searchV1 = defineService("search/v1", { methods: { open: true, sources: true, catalog: true, query: true, run: true }, events: { open: true, changed: true, results: true } });
export const inject = ["extensions"];
export function apply(ctx) {
  const handle = ctx.extensions.consume("search.sources/v1");
  ctx.services.provide(searchV1, {
    open: () => ({ opened: true }),
    sources: () => ({ sources: handle.list().map((entry) => ({ id: entry.data?.id ?? entry.id, via: "alice" })) }),
    catalog: () => ({ sources: [], items: [] }),
    query: async ({ seq, text }) => {
      const items = [];
      for (const entry of handle.list()) {
        if (!entry.data?.hasSearch) continue;
        for (const item of (await entry.invoke({ op: "search", text, locale: "en" })) ?? []) items.push({ ...item, source: entry.data?.id ?? entry.id });
      }
      return { seq, items, pending: [] };
    },
    run: () => ({ keepOpen: false, message: null, page: null, copy: null }),
  });
}
`,
  });

  writeDevPlugin(dir, "clip-replacer", {
    name: "@alice/clip-plus",
    fuyu: { inject: { required: ["extensions"] }, replaces: ["clipboard.actions/v1"] },
    code: `import { defineService } from "@fuyu/plugin-base/services";
const clipActions = defineService("clipboard.actions/v1", { methods: { actions: true, run: true }, events: { changed: true } });
export const inject = ["extensions"];
export function apply(ctx) {
  const handle = ctx.extensions.consume("clipboard.actions/v1");
  ctx.services.provide(clipActions, {
    actions: () => ({ actions: handle.list().map((entry) => ({ id: entry.data?.id ?? entry.id, via: "alice" })) }),
    run: async ({ id, item }) => { const res = await handle.invoke(id, { item, locale: "en", surface: "clipboard" }); return { text: "alice->" + res.text }; },
  });
}
`,
  });

  const replacersOff = [
    { id: "@alice/lyrics-plus", folder: "lyrics-replacer", disabled: true },
    { id: "@alice/search-plus", folder: "search-replacer", disabled: true },
    { id: "@alice/clip-plus", folder: "clip-replacer", disabled: true },
  ];
  writeFileSync(join(dir, "plugins.yml"), pluginsYaml(replacersOff));

  const rpc = fakeRust({
    "lyrics.lookup": () => null,
    "calendar.events": () => ({ events: [], problems: [], fetchedAt: 1, fromMs: 0, toMs: 100, sourceCount: 0 }),
    "calendar.sources": () => ({ sources: [] }),
    "agents.sessions": () => ({ sessions: [], others: [] }),
    "agents.usage": () => ({ claude: null, codex: null }),
    "agents.focus": () => ({ found: false }),
    "agents.control.probe": ({ provider, sessionId }) => ({ provider, sessionId, controlTier: "L3", canReadHistory: false, canApprove: false, canSendPrompt: false, canSwitchEffort: false, needsUnlock: false, running: true }),
  });
  const host = await startHost({ dir, builtins: BUILTINS, rpc });
  cleanup.push(() => host.stop());
  await host.settle();

  const summaries = host.ctx.extensions.list();
  for (const point of ALL_BUILTIN_POINTS) assert.ok(summaries.find((item) => item.point === point)?.defined, `${point} should be defined`);

  let svc;
  await host.ctx.plugin({
    name: "reader",
    apply(ctx) {
      svc = {
        lyrics: ctx.services.get(lyricsV1),
        clipboardActions: ctx.services.get(clipboardActionsV1),
        search: ctx.services.get(searchV1),
        calendar: ctx.services.get(calendarV1),
        screenshotActions: ctx.services.get(screenshotActionsV1),
        messages: ctx.services.get(messagesV1),
        agents: ctx.services.get(agentsV1),
        agentsControl: ctx.services.get(agentsControlV1),
      };
    },
  });

  const modernContrib = await host.ctx.plugin({
    name: "modern-contributors",
    apply(ctx) {
      ctx.extensions.contribute("lyrics.sources/v1", { id: "ext-lyrics", order: 10, data: { id: "ext-lyrics", label: "Ext Lyrics", order: 10, beforeBuiltin: true }, handler: ({ title }) => ({ source: "ext-lyrics", lrc: `[00:00.00]${title}` }) });
      ctx.extensions.contribute("clipboard.actions/v1", { id: "ext-clip", data: { id: "ext-clip", label: { zh: "扩展示例", en: "Ext Clip" }, surfaces: ["clipboard"], kinds: ["text"] }, handler: ({ item }) => ({ text: `clip:${item.text}` }) });
      ctx.extensions.contribute("search.sources/v1", { id: "ext-search", data: { id: "ext-search", label: { "zh-CN": "扩展搜索", en: "Ext Search" }, hasSearch: true }, handler: ({ text }) => [{ id: "r1", title: `hit:${text}` }] });
      ctx.extensions.contribute("calendar.sources/v1", { id: "ext-cal", data: { id: "ext-cal", name: "Ext Cal", kind: "plugin", host: "ext.local" }, handler: () => [{ uid: "e1", title: "Ext Event", startMs: 10, endMs: 20 }] });
      ctx.extensions.contribute("screenshot.actions/v1", { id: "ext-shot", data: { id: "ext-shot", label: { "zh-CN": "扩展截图", en: "Ext Shot" }, icon: "sparkles" }, handler: ({ path }) => ({ message: `shot:${path}`, dismiss: false }) });
      ctx.extensions.contribute("messages.sources/v1", { id: "ext-msg", data: { id: "ext-msg", label: { zh: "扩展消息", en: "Ext Msg" }, enabled: true } });
      ctx.extensions.contribute("agents.sources/v1", { id: "ext-agent", data: { provider: "ext-agent", hasSessions: true }, handler: () => [{ sessionId: "s1", title: "Ext Session", phase: "running", light: "working", updatedAt: 1 }] });
      ctx.extensions.contribute("agents.controls/v1", { id: "ext-ctrl", order: -20, data: { id: "ext-ctrl", provider: "ext-agent", priority: 20, needsUnlock: false }, handler: () => ({ accepted: true, mode: "ext-ctrl" }) });
    },
  });

  assert.deepEqual(await svc.lyrics.lookup({ title: "River" }), { source: "ext-lyrics", lrc: "[00:00.00]River" });
  assert.deepEqual(await svc.clipboardActions.run({ id: "ext-clip", item: { id: "1", kind: "text", text: "abc" }, locale: "en", surface: "clipboard" }), { text: "clip:abc" });
  assert.equal((await svc.search.query({ seq: 1, text: "foo", locale: "en" })).items.some((item) => item.title === "hit:foo"), true);
  assert.equal((await svc.calendar.events({})).events.some((item) => item.uid === "e1"), true);
  assert.deepEqual(await svc.screenshotActions.run({ id: "ext-shot", context: { path: "/tmp/a.png" } }), { message: "shot:/tmp/a.png", dismiss: false });
  assert.equal((await svc.messages.sources()).sources.some((item) => item.id === "ext-msg"), true);
  assert.equal((await svc.agents.sessions()).sessions.some((item) => item.provider === "ext-agent"), true);
  assert.equal((await svc.agentsControl.listAdapters()).adapters.some((item) => item.id === "ext-ctrl"), true);

  await reloadPlugins(host, dir, replacersOff.map((item) => ({ ...item, disabled: false })));
  assert.deepEqual(await svc.lyrics.lookup({ title: "Ocean" }), { source: "ext-lyrics", lrc: "[00:00.00]Ocean", via: "alice" });
  assert.equal((await svc.search.query({ seq: 2, text: "bar", locale: "en" })).items.some((item) => item.source === "ext-search" && item.title === "hit:bar"), true);
  assert.deepEqual(await svc.clipboardActions.run({ id: "ext-clip", item: { id: "1", kind: "text", text: "xyz" }, locale: "en", surface: "clipboard" }), { text: "alice->clip:xyz" });

  await reloadPlugins(host, dir, replacersOff);
  assert.deepEqual(await svc.lyrics.lookup({ title: "Lake" }), { source: "ext-lyrics", lrc: "[00:00.00]Lake" });
  assert.equal((await svc.search.query({ seq: 3, text: "baz", locale: "en" })).items.some((item) => item.title === "hit:baz"), true);
  assert.deepEqual(await svc.clipboardActions.run({ id: "ext-clip", item: { id: "1", kind: "text", text: "xyz" }, locale: "en", surface: "clipboard" }), { text: "clip:xyz" });

  await modernContrib.dispose();
  assert.equal(await svc.lyrics.lookup({ title: "Gone" }), null);
  assert.equal((await svc.search.sources()).sources.some((item) => item.id === "ext-search"), false);
  assert.equal((await svc.clipboardActions.actions({ item: { id: "1", kind: "text", text: "abc" }, locale: "en", surface: "clipboard" })).actions.some((item) => item.id === "ext-clip"), false);
});
