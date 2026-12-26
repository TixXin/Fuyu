import test from "node:test";
import assert from "node:assert/strict";
import { cardOf, DOCK_MAX, isIslandAction, livePicks, normalizePicks, paramValuesOf, promptOf, togglePick } from "../../../src/desktop/ui/features/actions/island/runModel.ts";

const result = (fields) => ({ runId: "r1", actionId: "local/abcd1234", state: "done", output: null, shown: [], ai: null, error: null, ...fields });

test("a confirmation keeps the input and the answered parameters so the rerun does not ask again", () => {
  const asked = promptOf(
    result({ state: "needs-confirm", input: "some text", confirm: { risk: "medium", reason: "first", sentences: [], commands: [] } }),
    { title: "T", surface: "clipboard", params: { lang: "ja" } },
    "zh-CN",
  );
  assert.equal(asked.kind, "confirm");
  assert.equal(asked.input, "some text");
  assert.deepEqual(asked.params, { lang: "ja" });
  assert.equal(asked.surface, "clipboard");
});

test("a question about something that is not text remembers that it cannot be sent again", () => {
  const ask = (input) => promptOf(result({ state: "needs-secrets", secrets: ["token"], input }), { title: "T", surface: "island" }, "en");
  assert.equal(ask({ type: "file", path: "C:/a.pdf" }).inputLost, true);
  assert.equal(ask("text").inputLost, undefined);
  assert.equal(ask(undefined).inputLost, undefined);
});

test("parameter fields take the label in the island language and fall back to the id", () => {
  const asked = promptOf(
    result({ state: "needs-params", params: [{ id: "lang", label: { "zh-CN": "语言", en: "Language" }, type: "select", options: ["en", "ja"], value: "ja" }, { id: "n", type: "number", value: 2 }, { id: "bad", type: "date" }] }),
    { title: "T", surface: "island" },
    "en",
  );
  assert.deepEqual(asked.fields.map((field) => [field.id, field.label, field.value]), [["lang", "Language", "ja"], ["n", "n", 2]]);
});

test("a number parameter that is not a number blocks the run", () => {
  const fields = [{ id: "n", label: "n", type: "number", options: [], value: 1 }, { id: "on", label: "on", type: "boolean", options: [], value: false }];
  assert.deepEqual(paramValuesOf(fields, { n: "abc", on: true }).bad, ["n"]);
  assert.deepEqual(paramValuesOf(fields, { n: " 2.5 ", on: true }), { values: { n: 2.5, on: true }, bad: [] });
});

test("the result card joins the show steps and offers the buttons any of them declared", () => {
  const card = cardOf(result({ shown: [{ text: { "zh-CN": "一", en: "one" }, actions: ["copy"] }, { text: { "zh-CN": "二", en: "two" }, actions: ["todo", "copy"] }], ai: { local: false } }), "T", "en");
  assert.equal(card.text, "one\n\ntwo");
  assert.deepEqual(card.buttons, ["copy", "todo"]);
  assert.deepEqual(card.ai, { local: false });
  assert.equal(cardOf(result({}), "T", "en"), null);
  assert.equal(cardOf(result({ state: "canceled", error: { step: 1, type: "http", code: "canceled", message: "x" } }), "T", "en"), null);
});

test("a failed run names the step and the plugin that is missing", () => {
  const card = cardOf(result({ state: "failed", error: { step: 3, type: "command", code: "plugin-missing", message: "m", data: { plugin: "@me/x" } } }), "T", "zh-CN");
  assert.deepEqual([card.kind, card.step, card.type, card.plugin], ["failed", 3, "command", "@me/x"]);
});

test("the side dock never holds more than four actions", () => {
  assert.equal(DOCK_MAX, 4);
  assert.deepEqual(normalizePicks({ dock: ["a", "b", "a", "c", "d", "e", 3], widget: "x" }), { dock: ["a", "b", "c", "d"], widget: [] });
  assert.equal(togglePick(["a", "b", "c", "d"], "e", DOCK_MAX), null);
  assert.deepEqual(togglePick(["a", "b", "c", "d"], "b", DOCK_MAX), ["a", "c", "d"]);
});

test("picks of deleted actions are dropped, but not while the actions are still unknown", () => {
  const picks = { dock: ["a", "b"], widget: ["b", "c"] };
  assert.deepEqual(livePicks(picks, new Set(["a", "c", "d"])), { dock: ["a"], widget: ["c"] });
  assert.deepEqual(livePicks(picks, new Set()), picks);
});

test("only actions meant for the island, made for this computer and switched on can be picked", () => {
  const entry = (fields) => ({ id: "x", doc: {}, available: true, missingSecrets: [], command: null, summary: { surfaces: ["island"] }, ...fields });
  assert.equal(isIslandAction(entry({})), true);
  assert.equal(isIslandAction(entry({ available: false })), false);
  assert.equal(isIslandAction(entry({ enabled: false })), false);
  assert.equal(isIslandAction(entry({ summary: { surfaces: ["clipboard"] } })), false);
});
