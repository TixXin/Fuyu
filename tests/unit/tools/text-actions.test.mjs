import assert from "node:assert/strict";
import { test } from "node:test";
import { aiRequestFor, builtInActions, failureOf, isAiAction, isCut, MAX_SENT_TEXT, searchQueryOf, todoOf } from "../../../src/desktop/ui/features/text-actions/actions.ts";
import { createClipboardActionRegistry } from "../../../src/desktop/ui/features/clipboard/host/actions.mjs";

const all = { translate: true, ai: true, todo: true, search: true, ask: true };

test("the bar lists translate, the AI actions, to-do, search and ask in that order, and drops what is off", () => {
  assert.deepEqual(builtInActions(all), ["translate", "explain", "summarize", "rewrite", "todo", "search", "ask"]);
  assert.deepEqual(builtInActions({ ...all, ai: false }), ["translate", "todo", "search", "ask"]);
  assert.deepEqual(builtInActions({ translate: false, ai: false, todo: true, search: false, ask: false }), ["todo"]);
  assert.ok(isAiAction("explain") && isAiAction("rewrite") && !isAiAction("translate") && !isAiAction("todo"));
});

test("an AI action sends the selection as the only user turn, with a prompt in the island's language", () => {
  const zh = aiRequestFor("summarize", "  一段很长的文字  ", "zh");
  assert.deepEqual(zh.messages, [{ role: "user", text: "一段很长的文字" }]);
  assert.match(zh.system, /简体中文/);
  const en = aiRequestFor("rewrite", "teh text", "en");
  assert.match(en.system, /Rewrite/);
  assert.notEqual(aiRequestFor("explain", "x", "en").system, en.system);
  assert.equal(aiRequestFor("explain", "长".repeat(MAX_SENT_TEXT + 10), "zh").messages[0].text.length, MAX_SENT_TEXT);
  assert.deepEqual([isCut("summarize", "长".repeat(MAX_SENT_TEXT + 1)), isCut("summarize", "长".repeat(MAX_SENT_TEXT)), isCut("translate", "长".repeat(MAX_SENT_TEXT + 1))], [true, false, false]);
});

test("errors become the setup guide, the plugin-off notice or the engine's own wording", () => {
  assert.deepEqual(failureOf({ code: "no-secret" }), { kind: "notConfigured" });
  assert.deepEqual(failureOf({ code: "no-address" }), { kind: "notConfigured" });
  assert.deepEqual(failureOf({ code: "not-ready" }), { kind: "off" });
  const failed = failureOf({ code: "engine-failed", message: "401", data: { reason: "translation.status", args: { status: 401 } } });
  assert.equal(failed.kind, "failed");
  assert.equal(failed.error.code, "translation.status");
});

test("a to-do takes the first non-empty line as its title and keeps the rest as the note", () => {
  assert.equal(todoOf("   \n  "), null);
  assert.deepEqual(todoOf("  买牛奶  "), { title: "买牛奶" });
  assert.deepEqual(todoOf("\n明天交周报\n\n  记得附上数据\n"), { title: "明天交周报", note: "明天交周报\n记得附上数据" });
  const long = todoOf("字".repeat(300));
  assert.equal(long.title.length, 120);
  assert.ok(long.title.endsWith("…"));
  assert.equal(long.note.length, 300);
});

test("search gets the selection on one line, cut to the search box limit", () => {
  assert.equal(searchQueryOf("  hello\n  world\t again "), "hello world again");
  assert.equal(searchQueryOf("a".repeat(800)).length, 500);
});

test("clipboard actions stay in the clipboard unless they also ask for the selection bar", () => {
  const registry = createClipboardActionRegistry();
  const run = () => undefined;
  registry.register({ id: "upper", label: { zh: "大写", en: "Upper" }, run });
  registry.register({ id: "both", label: { zh: "两处", en: "Both" }, surfaces: ["clipboard", "selection"], run });
  registry.register({ id: "only-selection", label: { zh: "只在划词", en: "Selection only" }, surfaces: ["selection"], match: (item) => item.kind === "text", run });
  const item = { id: "1", kind: "text", text: "abc", preview: "abc", hash: "h", createdAt: 1, copiedAt: 1 };
  assert.deepEqual(registry.forItem(item).map((spec) => spec.id), ["both", "upper"]);
  assert.deepEqual(registry.forItem(item, "clipboard").map((spec) => spec.id), ["both", "upper"]);
  assert.deepEqual(registry.forItem(item, "selection").map((spec) => spec.id), ["both", "only-selection"]);
  for (const surfaces of [[], ["island"], "selection", [1]]) {
    assert.throws(() => registry.register({ id: "bad", label: { zh: "坏", en: "Bad" }, surfaces, run }), { code: "bad-params" }, JSON.stringify(surfaces));
  }
});
