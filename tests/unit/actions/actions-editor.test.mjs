import assert from "node:assert/strict";
import { test } from "node:test";
import { checkAction } from "../../../packages/plugin-market/src/actions/index.mjs";
import { copyAsLocal, defaultStep, groupProblems, insertAt, moveStep, newLocalId, setInput, setStepField, variablesAt, variableToken, withStepId } from "../../../src/desktop/ui/features/actions/settings/draft.ts";
import { followSiteTitle, SEARCH_SITES, TEMPLATE_KEYS, templateDoc } from "../../../src/desktop/ui/features/actions/settings/templates.ts";

const STEP_TYPES = ["transform", "show", "copy", "paste", "openUrl", "todo", "note", "http", "ai", "command", "run"];

test("every template saves as it is in both languages, and each common search site gives a valid address", () => {
  for (const key of TEMPLATE_KEYS) {
    for (const locale of ["zh-CN", "en"]) {
      const result = checkAction(templateDoc(key, locale));
      assert.equal(result.ok, true, `${key} ${locale}: ${JSON.stringify(result.errors)}`);
      assert.equal(result.kind, "local");
    }
  }
  const github = SEARCH_SITES.find((site) => site.key === "GitHub");
  assert.ok(github, "GitHub is one of the sites, so a GitHub search needs no typing of addresses");
  for (const site of SEARCH_SITES) {
    const doc = templateDoc("search", "zh-CN");
    doc.steps[0].url = site.url;
    const result = checkAction(doc);
    assert.equal(result.ok, true, `${site.key}: ${JSON.stringify(result.errors)}`);
    assert.ok(result.summary.surfaces.includes("clipboard"), "a search action shows up in clipboard Ctrl+K without picking places");
  }
  const githubDoc = templateDoc("search", "en");
  githubDoc.steps[0].url = github.url;
  assert.deepEqual(checkAction(githubDoc).summary.domains, ["github.com"]);
});

test("new ids are local ids the validator accepts", () => {
  const values = [0, 0.5, 0.999999];
  let at = 0;
  const id = newLocalId(() => values[at++ % values.length]);
  assert.match(id, /^local\/[a-z0-9]{8}$/);
  assert.equal(checkAction({ ...templateDoc("blank", "en"), id }).ok, true);
});

test("an added step starts from the last output or the input, and only the steps that need the user's own values start invalid", () => {
  const base = templateDoc("blank", "en");
  for (const type of STEP_TYPES) {
    const doc = { ...base, steps: [...base.steps, defaultStep(type, base)] };
    const result = checkAction(doc);
    if (type === "command") assert.deepEqual(result.errors.map((error) => error.path), ["steps[1].command"]);
    else if (type === "run") assert.deepEqual(result.errors.map((error) => error.path), ["steps[1].program"]);
    else assert.equal(result.ok, true, `${type}: ${JSON.stringify(result.errors)}`);
  }
  const none = setInput(templateDoc("command", "en"), "none");
  assert.equal(defaultStep("copy", none, 0).text, "", "no input and nothing before it: nothing to refer to");
  assert.equal(defaultStep("copy", none).text, "{{prev}}");
});

test("problems land on the card of their step, and the rest on the basics", () => {
  const doc = { ...templateDoc("blank", "en"), steps: [{ type: "show", text: "{{prev}}" }, { type: "openUrl", url: "ftp://x/{{input}}" }] };
  doc.accepts = { input: "text", minLength: -1 };
  const grouped = groupProblems(checkAction(doc).errors);
  assert.deepEqual([...grouped.steps.keys()].sort(), [0, 1]);
  assert.equal(grouped.steps.get(0)[0].path, "text");
  assert.ok(grouped.steps.get(1).every((problem) => problem.path.startsWith("url")));
  assert.ok(grouped.other.length > 0 && grouped.other.every((problem) => !problem.path.startsWith("steps[")));
});

test("the variable menu offers only what a step can use, and naming an earlier step on insert gives a template the validator accepts", () => {
  const doc = templateDoc("ai", "en");
  doc.steps.push({ type: "copy", text: "" });
  assert.deepEqual(variablesAt(doc, 0).map((choice) => choice.kind), ["input", "today", "now"], "the first step has no earlier result");
  const later = variablesAt(doc, 2);
  const stepChoice = later.find((choice) => choice.kind === "step");
  assert.deepEqual(stepChoice, { kind: "step", index: 0, name: null });
  assert.ok(!later.some((choice) => choice.kind === "step" && choice.index === 1), "a show step has no output to refer to");

  const named = withStepId(doc, 0);
  assert.equal(named.doc.steps[0].id, named.name);
  assert.equal(doc.steps[0].id, undefined, "the original draft is left alone");
  const token = variableToken(stepChoice, named.name, false);
  const filled = insertAt("Summary: ", token, null, null);
  named.doc.steps[2].text = filled.text;
  assert.equal(checkAction(named.doc).ok, true, JSON.stringify(checkAction(named.doc).errors));
  assert.equal(filled.caret, filled.text.length);

  const taken = { ...doc, steps: [{ ...doc.steps[0] }, { type: "transform", id: "step1", op: "trim", text: "{{input}}" }, doc.steps[2]] };
  assert.notEqual(withStepId(taken, 0).name, "step1", "a new name never repeats another step's id");
  assert.equal(variableToken({ kind: "input" }, null, true), "{{input|url}}");
  assert.deepEqual(insertAt("abcd", "X", 1, 3), { text: "aXd", caret: 2 });
});

test("moving a step keeps every step and can break a reference, which the validator then reports on that card", () => {
  assert.deepEqual(moveStep(["a", "b", "c"], 0, 2), ["b", "c", "a"]);
  assert.deepEqual(moveStep(["a", "b", "c"], 2, -5), ["c", "a", "b"]);
  const doc = templateDoc("format", "en");
  const moved = { ...doc, steps: moveStep(doc.steps, 1, 0) };
  const grouped = groupProblems(checkAction(moved).errors);
  assert.ok(grouped.steps.has(0), "a copy of {{prev}} with nothing before it is marked on its card");
});

test("a copy of a market action becomes a local action that saves and no longer carries market fields", () => {
  const market = {
    format: 1,
    id: "@someone/shout",
    version: "1.2.0",
    engines: { fuyu: ">=0.8.0" },
    title: { "zh-CN": "大写", en: "Shout" },
    description: { "zh-CN": "转大写", en: "Uppercase" },
    accepts: { input: "text" },
    steps: [{ type: "transform", op: "upper", text: "{{input}}" }],
  };
  assert.equal(checkAction(market, { kind: "market" }).ok, true);
  const copy = copyAsLocal(market, "en", " (copy)", "local/abcd1234");
  assert.equal(copy.id, "local/abcd1234");
  assert.equal(copy.title, "Shout (copy)");
  assert.equal(copy.version, undefined);
  assert.equal(copy.engines, undefined);
  assert.equal(market.id, "@someone/shout");
  assert.equal(checkAction(copy).ok, true);
});

test("picking another site renames a search action whose name the user has not changed, and leaves a changed name alone", () => {
  const github = SEARCH_SITES.find((site) => site.key === "GitHub");
  const pick = (doc, url) => followSiteTitle({ ...doc, steps: [{ ...doc.steps[0], url }] }, 0, "url");
  assert.equal(pick(templateDoc("search", "zh-CN"), github.url).title, "用 GitHub 搜");
  assert.equal(pick(templateDoc("search", "en"), github.url).title, "Search with GitHub");
  assert.equal(pick(pick(templateDoc("search", "zh-CN"), github.url), SEARCH_SITES[3].url).title, "用 百度 搜");
  assert.equal(pick({ ...templateDoc("search", "zh-CN"), title: "查代码" }, github.url).title, "查代码");
  assert.deepEqual(pick({ ...templateDoc("search", "en"), title: { "zh-CN": "用 Google 搜", en: "Find it" } }, github.url).title, { "zh-CN": "用 GitHub 搜", en: "Find it" });
  assert.equal(pick(templateDoc("search", "zh-CN"), "https://example.com/?q={{input|url}}").title, "用 Google 搜");
  const doc = templateDoc("search", "zh-CN");
  assert.equal(followSiteTitle(doc, 0, "text"), doc);
});

test("clearing the prompt of a custom AI step keeps the step custom and asks for a prompt", () => {
  let doc = { format: 1, id: "local/abcd1234", title: "Ask", accepts: { input: "text" }, steps: [{ type: "ai", prompt: "Shorten it", text: "{{input}}" }] };
  doc = setStepField(doc, 0, "prompt", "");
  assert.equal(doc.steps[0].prompt, "");
  assert.deepEqual(checkAction(doc).errors.map((error) => error.path), ["steps[0].prompt"]);
  assert.equal("prompt" in setStepField(doc, 0, "prompt", undefined).steps[0], false, "going back to a ready-made task drops it");
});
