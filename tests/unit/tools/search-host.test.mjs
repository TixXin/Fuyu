import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { commandsV1, searchV1 } from "@fuyu/plugin-services";
import { CATALOG_WAIT_MS, createSearchRegistry, FIRST_WAIT_MS } from "../../../src/desktop/ui/features/search/host/registry.mjs";
import { openKeybindingFor } from "../../../src/desktop/ui/features/search/host/index.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const schedule = (callback, ms) => {
  const timer = setTimeout(callback, ms);
  return () => clearTimeout(timer);
};
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const label = { "zh-CN": "来源", en: "Source" };

async function until(check, ms = 2000) {
  const deadline = Date.now() + ms;
  while (!check() && Date.now() < deadline) await sleep(10);
  return check();
}

test("a second source with a taken id is refused and a taken keyword does nothing until the first one leaves", () => {
  const registry = createSearchRegistry({ schedule });
  const offFirst = registry.register({ id: "a", label, keyword: "f", items: () => [] });
  assert.throws(() => registry.register({ id: "a", label, items: () => [] }), { code: "conflict" });
  registry.register({ id: "b", label, keyword: "F", search: () => [] });
  const byId = () => Object.fromEntries(registry.sources().map((source) => [source.id, source]));
  assert.equal(byId().a.keyword, "f");
  assert.deepEqual([byId().b.keyword, byId().b.keywordTaken], [null, true]);
  offFirst();
  assert.deepEqual([byId().b.keyword, byId().b.keywordTaken], ["f", false]);
});

test("a source without items() or search(), or without both labels, cannot register", () => {
  const registry = createSearchRegistry({ schedule });
  assert.throws(() => registry.register({ id: "x", label }), { code: "bad-params" });
  assert.throws(() => registry.register({ id: "x", label: { en: "X" }, items: () => [] }), { code: "bad-params" });
});

test("query answers what came within the first wait, sends late sources as results, and drops a superseded query", async () => {
  const late = [];
  const registry = createSearchRegistry({ schedule, onResults: (payload) => late.push(payload) });
  const signals = [];
  registry.register({ id: "fast", label, search: ({ text }) => [{ id: "1", title: `fast ${text}`, score: 2 }] });
  registry.register({
    id: "slow",
    label,
    timeoutMs: 2000,
    search: ({ text }, { signal }) => {
      signals.push(signal);
      return sleep(FIRST_WAIT_MS + 150).then(() => [{ id: "2", title: `slow ${text}` }]);
    },
  });
  const first = await registry.query({ seq: 1, text: "ab", source: null, locale: "en" });
  assert.deepEqual(first.items, [{ source: "fast", id: "1", title: "fast ab", score: 1 }]);
  assert.deepEqual(first.pending, ["slow"]);
  assert.ok(await until(() => late.length === 1));
  assert.deepEqual(late[0], { seq: 1, source: "slow", items: [{ source: "slow", id: "2", title: "slow ab", score: 0.5 }] });

  const second = registry.query({ seq: 2, text: "cd", source: null, locale: "en" });
  await sleep(20);
  await registry.query({ seq: 3, text: "ef", source: null, locale: "en" });
  assert.equal(signals[1].aborted, true);
  await second;
  await sleep(FIRST_WAIT_MS + 250);
  assert.deepEqual(late.map((payload) => payload.seq), [1, 3]);
});

test("a query source that times out or throws gives nothing and says why, without hurting the others", async () => {
  const registry = createSearchRegistry({ schedule });
  registry.register({ id: "stuck", label, timeoutMs: 60, search: () => new Promise(() => {}) });
  registry.register({ id: "broken", label, search: () => { throw new Error("boom"); } });
  registry.register({ id: "fine", label, minLength: 2, search: () => [{ id: "x", title: "X" }] });
  const answer = await registry.query({ seq: 1, text: "a", source: null, locale: "zh-CN" });
  assert.deepEqual(answer.items, []);
  await sleep(100);
  const status = Object.fromEntries(registry.sources().map((source) => [source.id, source.lastError]));
  assert.deepEqual(status, { stuck: "timeout", broken: "boom", fine: null });
  const scoped = await registry.query({ seq: 2, text: "ab", source: "fine", locale: "zh-CN" });
  assert.deepEqual(scoped.items.map((item) => item.id), ["x"]);
});

test("a source that changes while its items are still loading is asked again instead of keeping what it had", async () => {
  const loads = [];
  const registry = createSearchRegistry({ schedule });
  registry.register({ id: "apps", label, items: () => new Promise((resolve) => loads.push(resolve)) });

  const first = registry.catalog({ locale: "en" });
  assert.ok(await until(() => loads.length === 1));
  registry.changed("apps");
  const second = registry.catalog({ locale: "en" });
  await until(() => loads.length === 2, 200);
  loads[1]?.([{ id: "kept", title: "Kept" }]);
  loads[0]([{ id: "kept", title: "Kept" }, { id: "gone", title: "Gone" }]);
  await first;
  assert.deepEqual((await second).items.map((item) => item.id), ["kept"]);
  assert.deepEqual((await registry.catalog({ locale: "en" })).items.map((item) => item.id), ["kept"]);
  await assert.rejects(registry.run({ source: "apps", id: "gone", text: "", locale: "en" }), { code: "not-found" });
});

test("a source that answers after the catalog stopped waiting says so once and its items are there next time", async () => {
  let changes = 0;
  let loads = 0;
  const registry = createSearchRegistry({ schedule, onChange: () => (changes += 1) });
  registry.register({ id: "slow", label, cacheMs: 0, items: () => {
    loads += 1;
    return sleep(CATALOG_WAIT_MS + 150).then(() => [{ id: "late", title: "Late" }]);
  } });
  changes = 0;
  assert.deepEqual((await registry.catalog({ locale: "en" })).items, []);
  assert.ok(await until(() => changes === 1), "nobody was told the items had arrived");
  assert.deepEqual((await registry.catalog({ locale: "en" })).items.map((item) => item.id), ["late"]);
  assert.deepEqual([changes, loads], [1, 1]);
});

test("a pinned result of a query source runs after a restart by asking the source for its title again", async () => {
  const asked = [];
  let opened = null;
  const registry = createSearchRegistry({ schedule });
  registry.register({
    id: "files",
    label,
    minLength: 2,
    search: ({ text }) => {
      asked.push(text);
      return [{ id: "C:/a/report.pdf", title: "report.pdf" }, { id: "C:/b/report.pdf", title: "report.pdf" }];
    },
    run: (item) => {
      opened = item.id;
    },
  });
  await registry.run({ source: "files", id: "C:/b/report.pdf", title: "report.pdf", text: "", locale: "en" });
  assert.deepEqual([asked, opened], [["report.pdf"], "C:/b/report.pdf"]);
  await assert.rejects(registry.run({ source: "files", id: "C:/c/report.pdf", title: "report.pdf", text: "", locale: "en" }), { code: "not-found" });
  await assert.rejects(registry.run({ source: "files", id: "C:/c/report.pdf", text: "", locale: "en" }), { code: "not-found" });
});

test("catalog keeps a source's items until it says they changed, and run only takes items it handed out", async () => {
  let version = 1;
  let ran = null;
  const registry = createSearchRegistry({ schedule });
  registry.register({
    id: "apps",
    label,
    items: ({ locale }) => [{ id: "a", title: `App ${version} ${locale}`, keywords: ["one", 2, ""] }, { id: "a", title: "dup" }, { title: "no id" }],
    run: (item, context) => {
      ran = [item.id, context.text];
      return { message: "done" };
    },
  });
  registry.register({ id: "calc", label, search: ({ text }) => [{ id: "r", title: `${text} = 2`, copy: "2" }] });
  registry.register({ id: "flaky", label, items: () => { throw new Error("nope"); } });

  const first = await registry.catalog({ locale: "en" });
  assert.deepEqual(first.items, [{ source: "apps", id: "a", title: "App 1 en", keywords: ["one"] }]);
  version = 2;
  assert.equal((await registry.catalog({ locale: "en" })).items[0].title, "App 1 en");
  assert.equal(registry.changed("apps"), true);
  assert.equal((await registry.catalog({ locale: "en" })).items[0].title, "App 2 en");

  assert.deepEqual(await registry.run({ source: "apps", id: "a", text: "x", locale: "en" }), { keepOpen: true, message: "done", page: null, copy: null });
  assert.deepEqual(ran, ["a", "x"]);
  await assert.rejects(registry.run({ source: "calc", id: "r", text: "", locale: "en" }), { code: "not-found" });
  await registry.query({ seq: 1, text: "1+1", source: null, locale: "en" });
  assert.deepEqual(await registry.run({ source: "calc", id: "r", text: "", locale: "en" }), { keepOpen: false, message: null, page: null, copy: "2" });
  await assert.rejects(registry.run({ source: "gone", id: "r" }), { code: "not-found" });
});

test("the search plugin lists plugin commands and third-party sources, runs them, copies what a source hands out and asks the island to open", async () => {
  const dir = mkdtempSync(join(tmpdir(), "search-host-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const host = await startHost({ dir, builtins: BUILTINS });
  cleanup.push(() => host.stop());
  await host.settle();
  let service;
  let commands;
  await host.ctx.plugin({
    name: "asker",
    apply: (ctx) => {
      service = ctx.services.get(searchV1);
      commands = ctx.services.get(commandsV1);
    },
  });

  let hello = 0;
  let picked = null;
  const notes = await host.ctx.plugin({
    name: "notes",
    inject: ["commands"],
    apply: (ctx) => {
      ctx.commands.register("hello", () => void (hello += 1), { title: { "zh-CN": "打招呼", en: "Say hello" } });
      ctx.inject(["search.sources"], (inner) => {
        inner.searchSources.register({
          id: "@someone/notes",
          label: { "zh-CN": "笔记", en: "Notes" },
          icon: "notebook",
          items: () => [{ id: "n1", title: "周报", keywords: ["weekly"] }],
          run: (item) => {
            picked = item.id;
          },
        });
      });
    },
  });

  await host.ctx.plugin({
    name: "sums",
    apply: (ctx) => {
      ctx.inject(["search.sources"], (inner) => {
        inner.searchSources.register({ id: "@someone/sums", label: { "zh-CN": "求和", en: "Sums" }, search: ({ text }) => [{ id: text, title: `${text} = 3`, copy: "3" }] });
      });
    },
  });

  let catalog = null;
  const deadline = Date.now() + 2000;
  while (Date.now() < deadline) {
    catalog = await service.catalog({ locale: "en" });
    if (catalog.items.some((item) => item.source === "@someone/notes") && catalog.items.some((item) => item.title === "Say hello")) break;
    await sleep(20);
  }
  const summed = await service.query({ seq: 1, text: "1+2", locale: "en" });
  assert.deepEqual(summed.items.map((item) => [item.source, item.title]), [["@someone/sums", "1+2 = 3"]]);
  assert.equal((await service.run({ source: "@someone/sums", id: "1+2", locale: "en" })).copy, "3");
  assert.ok(catalog.sources.some((source) => source.id === "market" && source.keyword === "m"));
  assert.ok(catalog.items.some((item) => item.source === "market" && item.id === "home"));
  const command = catalog.items.find((item) => item.source === "commands" && item.title === "Say hello");
  assert.ok(command, JSON.stringify(catalog.items));
  assert.ok(command.keywords.includes("打招呼"));
  assert.ok(!catalog.items.some((item) => item.source === "commands" && item.id.startsWith("search#")));
  await service.run({ source: "commands", id: command.id, locale: "en" });
  assert.equal(hello, 1);
  await service.run({ source: "@someone/notes", id: "n1", locale: "en" });
  assert.equal(picked, "n1");

  let opened = 0;
  service.on("open", () => void (opened += 1));
  const listed = (await commands.list({})).items.find((item) => item.pluginId === "search" && item.id === "open");
  assert.equal(listed?.defaultKeybinding, openKeybindingFor(process.platform));
  await commands.run({ plugin: "search", command: "open" });
  assert.ok(await until(() => opened === 1));

  await notes.dispose();
  const left = await service.sources({});
  assert.ok(!left.sources.some((source) => source.id === "@someone/notes"));

  const searchHooks = () =>
    Object.entries(host.ctx.events._hooks)
      .filter(([name]) => name.startsWith("service:"))
      .flatMap(([, list]) => list)
      .filter((hook) => hook.ctx?.[Symbol.for("cordis.entry")]?.options?.id === "search").length;
  assert.equal(searchHooks(), 2);
  [...host.ctx.loader.entries()].find((entry) => entry.options.id === "search").update({ disabled: true });
  assert.ok(await until(() => searchHooks() === 0), "search left a service listener behind");
});

test("a source registered by an installed plugin names that plugin, so the island opens only that plugin's pages", async () => {
  const dir = mkdtempSync(join(tmpdir(), "search-owner-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  const pkg = join(dir, "packages", "@ann", "marks");
  mkdirSync(pkg, { recursive: true });
  writeFileSync(join(dir, "plugins.yml"), '- id: "@ann/marks"\n  source: market\n');
  writeFileSync(join(pkg, "icon.svg"), "<svg/>");
  writeFileSync(
    join(pkg, "package.json"),
    JSON.stringify({
      name: "@ann/marks",
      version: "1.0.0",
      type: "module",
      license: "MIT",
      repository: "github:ann/marks",
      engines: { fuyu: ">=0.5.0" },
      fuyu: {
        manifest: 1,
        displayName: { "zh-CN": "标记", en: "Marks" },
        description: { "zh-CN": "标记", en: "Marks" },
        icon: "icon.svg",
        categories: ["utilities"],
        host: "host.mjs",
        inject: { required: ["search.sources"] },
        commands: [{ id: "find", title: { "zh-CN": "找", en: "Find" }, mode: "view", keywords: ["shuqian"] }],
      },
    }),
  );
  writeFileSync(
    join(pkg, "host.mjs"),
    [
      'export const name = "marks";',
      'export const inject = ["search.sources"];',
      "export function apply(ctx) {",
      '  ctx.searchSources.register({ id: "@ann/marks", label: { "zh-CN": "标记", en: "Marks" }, items: () => [{ id: "m", title: "Mark" }], run: () => ({ page: "marks" }) });',
      "}",
    ].join("\n"),
  );
  const host = await startHost({ dir, builtins: BUILTINS });
  cleanup.push(() => host.stop());
  await host.settle();
  let service;
  await host.ctx.plugin({ name: "asker", apply: (ctx) => void (service = ctx.services.get(searchV1)) });
  let sources = [];
  for (let tries = 0; tries < 100 && !sources.some((source) => source.id === "@ann/marks"); tries += 1) {
    sources = (await service.sources({})).sources;
    if (!sources.some((source) => source.id === "@ann/marks")) await sleep(20);
  }
  assert.equal(sources.find((source) => source.id === "@ann/marks").plugin, "@ann/marks");
  assert.equal(sources.find((source) => source.id === "commands").plugin, null);
  const catalog = await service.catalog({ locale: "en" });
  const command = catalog.items.find((item) => item.source === "commands" && item.id === "@ann/marks#find");
  assert.ok(command?.keywords.includes("shuqian"), "a command's manifest keywords reach search");
  assert.equal((await service.run({ source: "@ann/marks", id: "m" })).page, "marks");
});

test("the open key is Ctrl+Alt+Space on Windows and Control+Option+Command+Space on the Mac, clear of the input source switch", () => {
  assert.equal(openKeybindingFor("win32"), "Ctrl+Alt+Space");
  assert.equal(openKeybindingFor("darwin"), "Ctrl+Alt+Win+Space");
});

test("running search open while the island window is closed summons the island to search and delivers the pending open once the island subscribes", async () => {
  const dir = mkdtempSync(join(tmpdir(), "search-closed-island-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const host = await startHost({ dir, builtins: BUILTINS });
  cleanup.push(() => host.stop());
  await host.settle();

  let service;
  let commands;
  await host.ctx.plugin({
    name: "caller",
    apply: (ctx) => {
      service = ctx.services.get(searchV1);
      commands = ctx.services.get(commandsV1);
    },
  });

  let connected = [];
  const published = [];
  const summoned = [];
  const windows = {
    connected: () => connected,
    publish: (event, data, opts) => published.push([event, data, opts]),
  };
  host.serviceHub.attachWindows(windows);
  host.islandControl.attachWindows(windows);
  host.islandControl.attach({
    call: async (method, params) => {
      summoned.push([method, params]);
      return null;
    },
  });

  await commands.run({ plugin: "search", command: "open" });
  assert.ok(await until(() => summoned.length === 1));
  assert.deepEqual(summoned[0], [
    "island.pluginRequest",
    { id: summoned[0][1].id, action: "openBuiltin", plugin: "search", page: "search" },
  ]);

  connected = ["island"];
  host.serviceHub.windowCall("service.on", { service: "search/v1", event: "open" }, "island");
  host.islandControl.settle({ id: summoned[0][1].id, value: null }, "island");

  const openEvents = () =>
    published
      .filter(([event, msg]) => event === "service" && msg?.service === "search/v1" && msg?.event === "open")
      .map(([, msg]) => msg.data);

  assert.deepEqual(openEvents(), [{ query: "", summoned: true }]);

  await commands.run({ plugin: "search", command: "open" });
  assert.equal(summoned.length, 1);
  assert.deepEqual(openEvents(), [{ query: "", summoned: true }, { query: "" }]);

  for (let i = 0; i < 4; i += 1) {
    connected = [];
    host.serviceHub.dropSubscriber("island");
    await service.open({ query: `q-${i}` });
    assert.ok(await until(() => summoned.length === i + 2));
    host.islandControl.settle({ id: summoned[summoned.length - 1][1].id, value: null }, "island");
  }

  connected = ["island"];
  host.serviceHub.windowCall("service.on", { service: "search/v1", event: "open" }, "island");
  assert.deepEqual(openEvents().at(-1), { query: "q-3", summoned: true });
});
