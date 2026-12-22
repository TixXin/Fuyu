import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { actionsV1, searchV1, textActionsV1 } from "@fuyu/plugin-services";
import { SEARCH_MATCH_SCORE, SEARCH_SOURCE, actionSearchItem, actionSearchSource, refusalOf } from "../../../src/desktop/ui/features/actions/host/searchSource.mjs";
import { catalogItemOf } from "../../../src/desktop/ui/features/search/host/spec.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(check, ms = 3000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    const value = await check();
    if (value) return value;
    await sleep(10);
  }
  return check();
}

const GITHUB = {
  format: 1,
  id: "local/github01",
  title: { "zh-CN": "用 GitHub 搜", en: "Search GitHub" },
  description: { "zh-CN": "在 GitHub 上搜代码", en: "Search code on GitHub" },
  icon: "globe",
  keywords: ["代码"],
  keyword: "GH",
  accepts: { input: "text" },
  surfaces: ["search"],
  steps: [{ type: "show", text: "https://github.com/search?q={{input|url}}" }],
};

const SHOUT = {
  format: 1,
  id: "local/shout002",
  title: { "zh-CN": "大写", en: "Shout" },
  keyword: "喊",
  accepts: { input: "text", match: { regex: "^[a-z ]+$" } },
  surfaces: ["selection", "search"],
  steps: [
    { id: "up", type: "transform", op: "upper", text: "{{input}}" },
    { type: "show", text: { "zh-CN": "结果 {{steps.up}}", en: "Got {{steps.up}}" } },
  ],
};

const PING = {
  format: 1,
  id: "local/ping0001",
  title: "Ping",
  surfaces: ["search", "island"],
  steps: [{ type: "http", method: "GET", url: "https://api.example.com/ping" }],
};

const CLIP_ONLY = { ...SHOUT, id: "local/cliponly", title: "Clip only", keyword: undefined, surfaces: ["clipboard"] };

const recordOf = (doc, input, extra = {}) => ({ doc, summary: { input, surfaces: doc.surfaces }, available: true, disabled: false, ...extra });

test("search items come straight from the action file, and catalog items keep an action's own trigger word", () => {
  assert.deepEqual(actionSearchItem(GITHUB, "en"), {
    id: "local/github01",
    title: "Search GitHub",
    subtitle: "Search code on GitHub · gh …",
    icon: "globe",
    dedupe: "action:local/github01",
    keywords: ["用 GitHub 搜", "代码"],
    keyword: "gh",
  });
  assert.equal(actionSearchItem(GITHUB, "zh-CN").title, "用 GitHub 搜");
  assert.equal(catalogItemOf(SEARCH_SOURCE, actionSearchItem(SHOUT, "zh-CN")).keyword, "喊", "a Chinese trigger word survives the search host");
  assert.equal(catalogItemOf(SEARCH_SOURCE, { id: "x", title: "X", keyword: "has space" }).keyword, undefined);
  assert.equal(catalogItemOf(SEARCH_SOURCE, { id: "x", title: "X", keyword: "a{b" }).keyword, undefined);
});

test("a text action refuses empty or unfitting text before it runs, in the island's language", () => {
  const shout = recordOf(SHOUT, "text");
  assert.equal(refusalOf(shout, "hello", "en"), null);
  assert.equal(refusalOf(shout, "", "zh-CN"), "「大写」要接文字：输入 喊 加空格，再接文字");
  assert.equal(refusalOf(shout, "  ", "en"), '"Shout" needs text: type 喊, a space, then the text');
  assert.equal(refusalOf(shout, "Hello 42", "en"), '"Shout" does not take this text');
  assert.equal(refusalOf(recordOf(PING, "none"), "", "en"), null, "an action without text needs nothing typed");
});

test("the source lists only search actions that can run here, offers matching actions for typed text and waits for a run only so long", async () => {
  const records = new Map([
    [GITHUB.id, recordOf(GITHUB, "text")],
    [SHOUT.id, recordOf(SHOUT, "text")],
    [PING.id, recordOf(PING, "none", { disabled: true })],
    [CLIP_ONLY.id, recordOf(CLIP_ONLY, "text")],
    ["local/elsewhere", recordOf({ ...GITHUB, id: "local/elsewhere" }, "text", { available: false })],
  ]);
  const launched = [];
  let answer = () => Promise.resolve({ state: "done" });
  const timers = [];
  const source = actionSearchSource({
    records,
    launch: (id, options) => {
      launched.push({ id, ...options });
      return answer();
    },
    schedule: (callback, ms) => {
      const timer = { callback, ms, canceled: false };
      timers.push(timer);
      return () => void (timer.canceled = true);
    },
  });

  assert.deepEqual((await source.items({ locale: "en" })).map((item) => item.id), [GITHUB.id, SHOUT.id]);
  assert.deepEqual(await source.search({ text: "hello there", locale: "en" }), [
    { id: SHOUT.id, title: "Shout", subtitle: "喊 …", dedupe: `action:${SHOUT.id}`, score: SEARCH_MATCH_SCORE },
  ]);
  assert.deepEqual(await source.search({ text: "Hello 42", locale: "en" }), [], "accepts.match keeps unfitting text away, and actions without a match never chase every query");

  assert.deepEqual(await source.run({ id: GITHUB.id }, { text: "tauri", locale: "en" }), {});
  assert.deepEqual(launched.at(-1), { id: GITHUB.id, input: "tauri", surface: "search" });
  assert.equal(timers.at(-1).canceled, true, "a quick run leaves no timer");
  assert.deepEqual(await source.run({ id: SHOUT.id }, { text: "Hello 42", locale: "en" }), { message: '"Shout" does not take this text' });
  assert.equal(launched.length, 1, "refused text never reaches the runner");

  answer = () => Promise.resolve({ state: "needs-confirm" });
  assert.deepEqual(await source.run({ id: GITHUB.id }, { text: "x", locale: "en" }), { keepOpen: true }, "search stays open while the island asks");

  answer = () => new Promise(() => undefined);
  const slow = source.run({ id: GITHUB.id }, { text: "slow", locale: "en" });
  await until(() => timers.length === 3);
  timers.at(-1).callback();
  assert.deepEqual(await slow, {}, "a long run goes on behind the collapsed island");

  await assert.rejects(source.run({ id: PING.id }, { text: "" }), { code: "not-found" });
  await assert.rejects(source.run({ id: "local/gone" }, { text: "" }), { code: "not-found" });
});

async function open() {
  const dir = mkdtempSync(join(tmpdir(), "actions-surfaces-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const fetchImpl = async () => new Response("pong");
  const host = await startHost({ dir, dataDir: join(dir, "data"), builtins: BUILTINS, fetchImpl });
  cleanup.push(() => host.stop());
  await host.settle();
  let actions;
  let search;
  let textActions;
  await host.ctx.plugin({
    name: "caller",
    apply: (ctx) => {
      actions = ctx.services.get(actionsV1);
      search = ctx.services.get(searchV1);
      textActions = ctx.services.get(textActionsV1);
    },
  });
  assert.ok(actions);
  return { actions: new Proxy({}, { get: (_, method) => (params) => host.serviceHub.callFromWindow({ service: "actions/v1", method, params }, "settings") }), pluginActions: actions, search, textActions };
}

test("saved actions show up in unified search and the selection bar without touching the action file", async () => {
  const { actions, pluginActions, search, textActions } = await open();
  await actions.save({ doc: GITHUB });
  await actions.save({ doc: SHOUT });
  await actions.save({ doc: PING });

  const catalog = await until(async () => {
    const found = await search.catalog({ locale: "en" });
    return found.items.filter((item) => item.source === SEARCH_SOURCE).length === 3 ? found : null;
  });
  assert.ok(catalog, "all three search actions are listed");
  assert.equal(catalog.sources.find((source) => source.id === SEARCH_SOURCE)?.kind, "both");
  assert.equal(catalog.items.find((item) => item.id === GITHUB.id)?.keyword, "gh");

  const typed = await search.query({ seq: 1, text: "make it loud", locale: "en" });
  assert.deepEqual(typed.items.filter((item) => item.source === SEARCH_SOURCE).map((item) => item.id), [SHOUT.id]);

  const events = [];
  pluginActions.on("run", (event) => void events.push(event));
  assert.deepEqual(await search.run({ source: SEARCH_SOURCE, id: GITHUB.id, text: "fuyu island", locale: "en" }), { keepOpen: false, message: null, page: null, copy: null });
  const done = await until(() => events.find((event) => event.state === "done" && event.actionId === GITHUB.id));
  assert.equal(done.surface, "search");
  assert.equal(done.result.shown[0].text.en, "https://github.com/search?q=fuyu%20island");

  const refused = await search.run({ source: SEARCH_SOURCE, id: SHOUT.id, text: "Not 42", locale: "zh-CN" });
  assert.deepEqual(refused, { keepOpen: true, message: "「大写」用不了这段文字", page: null, copy: null });

  const asking = await search.run({ source: SEARCH_SOURCE, id: PING.id, text: "", locale: "en" });
  assert.equal(asking.keepOpen, true);
  const confirm = await until(() => events.find((event) => event.actionId === PING.id && event.state === "needs-confirm"));
  assert.equal(confirm.surface, "search", "the island hears which entry to rerun from");

  const bar = await textActions.actions({ text: "hello", locale: "en" });
  assert.deepEqual(bar.actions.filter((action) => action.id.startsWith("action:")).map((action) => action.id), [`action:${SHOUT.id}`]);
  assert.deepEqual((await textActions.actions({ text: "Hello 42" })).actions.filter((action) => action.id.startsWith("action:")), [], "accepts.match holds in the bar too");
  assert.deepEqual(await textActions.run({ id: `action:${SHOUT.id}`, text: "hello", locale: "en" }), { text: "Got HELLO" });

  await actions.setEnabled({ id: SHOUT.id, enabled: false });
  const after = await until(async () => {
    const found = await search.catalog({ locale: "en" });
    return found.items.some((item) => item.id === SHOUT.id) ? null : found;
  });
  assert.ok(after, "a turned-off action leaves search");
  assert.deepEqual((await textActions.actions({ text: "hello" })).actions.filter((action) => action.id.startsWith("action:")), []);
});
