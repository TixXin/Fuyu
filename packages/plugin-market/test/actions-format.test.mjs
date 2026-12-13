import assert from "node:assert/strict";
import { test } from "node:test";
import { MAX_ACTION_BYTES, actionKind, checkAction, checkActionText, surfacesOf } from "../src/actions/index.mjs";
import { errorPaths, localAction, marketAction, warningPaths } from "./actionFixtures.mjs";

const omit = (doc, ...keys) => Object.fromEntries(Object.entries(doc).filter(([key]) => !keys.includes(key)));

test("the example from the design passes as a market action", () => {
  const result = checkAction(marketAction());
  assert.equal(result.ok, true);
  assert.equal(result.kind, "market");
  assert.deepEqual(result.errors, []);
  assert.deepEqual(result.warnings, []);
});

test("the id says whether it is a market action or a local one", () => {
  assert.equal(actionKind("@someone/search-github"), "market");
  assert.equal(actionKind("local/a1b2c3d4"), "local");
  for (const id of ["local/A1B2C3D4", "local/a1b2c3d", "local/a1b2c3d4e", "someone/x", "@Someone/x", "", 7]) assert.equal(actionKind(id), null, String(id));
  assert.deepEqual(errorPaths(localAction({ id: "mine" })), ["id"]);
  assert.deepEqual(errorPaths(localAction(), { kind: "market" }), ["id"]);
  assert.deepEqual(errorPaths(marketAction(), { kind: "local" }), ["id"]);
});

test("a market action needs version, both languages, description and engines", () => {
  const bare = omit(marketAction(), "version", "description", "engines");
  assert.deepEqual(errorPaths(bare), ["version", "description", "engines.fuyu"]);
  assert.deepEqual(errorPaths(marketAction({ title: "Summarize" })), ["title"]);
  assert.deepEqual(errorPaths(marketAction({ title: { en: "Summarize" } })), ["title"]);
  assert.deepEqual(errorPaths(marketAction({ version: "1.0", engines: { fuyu: "soon" } })), ["version", "engines.fuyu"]);
});

test("a local action may leave those out and use a plain title", () => {
  assert.deepEqual(errorPaths(localAction()), []);
  assert.deepEqual(errorPaths(localAction({ title: { "zh-CN": "我的" } })), []);
  assert.deepEqual(errorPaths(localAction({ title: "" })), ["title"]);
  assert.deepEqual(errorPaths(localAction({ title: { fr: "Le mien" } })), ["title"]);
  assert.deepEqual(errorPaths(localAction({ version: "next" })), ["version"]);
});

test("format must be 1 or 2, and the document must be an object", () => {
  assert.deepEqual(errorPaths(localAction({ format: 1 })), []);
  assert.deepEqual(errorPaths(localAction({ format: 2 })), []);
  assert.deepEqual(errorPaths(localAction({ format: 3 })), ["format"]);
  assert.deepEqual(errorPaths(omit(localAction(), "format")), ["format"]);
  assert.deepEqual(errorPaths([]), [""]);
  assert.deepEqual(errorPaths(null), [""]);
});

test("a top-level field this version does not know is a warning, not an error", () => {
  const doc = localAction({ color: "blue", triggers: ["daily"] });
  assert.equal(checkAction(doc).ok, true);
  assert.deepEqual(warningPaths(doc), ["color", "triggers"]);
});

test("icon, keywords, keyword, platforms and keybinding are checked when present", () => {
  assert.deepEqual(errorPaths(localAction({ icon: "list-plus" })), []);
  assert.deepEqual(errorPaths(localAction({ icon: "emoji:🔍" })), []);
  assert.deepEqual(errorPaths(localAction({ icon: "text:GH" })), []);
  assert.deepEqual(errorPaths(localAction({ icon: "https://x.com/a.png" })), ["icon"]);
  assert.deepEqual(errorPaths(localAction({ icon: "text:LONG" })), ["icon"]);
  assert.deepEqual(errorPaths(localAction({ keywords: new Array(17).fill("a") })), ["keywords"]);
  assert.deepEqual(errorPaths(localAction({ keywords: ["x".repeat(33)] })), ["keywords"]);
  assert.deepEqual(errorPaths(localAction({ keyword: "gh" })), []);
  assert.deepEqual(errorPaths(localAction({ keyword: "g h" })), ["keyword"]);
  assert.deepEqual(errorPaths(localAction({ platforms: ["windows"] })), []);
  assert.deepEqual(errorPaths(localAction({ platforms: ["linux"] })), ["platforms"]);
  assert.deepEqual(errorPaths(localAction({ platforms: [] })), ["platforms"]);
  assert.deepEqual(errorPaths(localAction({ keybinding: "" })), ["keybinding"]);
});

test("accepts: input is none or text, and match and lengths only go with text", () => {
  assert.deepEqual(errorPaths(localAction({ accepts: { input: "text", match: "url", minLength: 1, maxLength: 20000 } })), []);
  assert.deepEqual(errorPaths(localAction({ accepts: { input: "text", match: { regex: "^\\d{10,13}$" } } })), []);
  assert.deepEqual(errorPaths(localAction({ accepts: { input: "image" } })), ["accepts.input"]);
  assert.deepEqual(errorPaths(localAction({ accepts: "text" })), ["accepts"]);
  assert.deepEqual(errorPaths(localAction({ accepts: { input: "text", match: "phone" } })), ["accepts.match"]);
  assert.deepEqual(errorPaths(localAction({ accepts: { input: "text", minLength: 5, maxLength: 4 } })), ["accepts.maxLength"]);
  assert.deepEqual(errorPaths(localAction({ accepts: { input: "text", minLength: -1, maxLength: 0 } })), ["accepts.minLength", "accepts.maxLength"]);
  const none = localAction({ accepts: { input: "none", match: "url", minLength: 1 }, steps: [{ type: "show", text: "hi" }] });
  assert.deepEqual(errorPaths(none), ["accepts.match", "accepts.minLength"]);
});

test("format 2 accepts semantic payload inputs (url, file, files, image, json)", () => {
  for (const input of ["none", "text", "url", "file", "files", "image", "json"]) {
    const steps = input === "none" ? [{ type: "show", text: "hi" }] : [{ type: "copy", text: "{{input}}" }];
    assert.deepEqual(errorPaths(localAction({ format: 2, accepts: { input }, steps })), [], input);
  }
  assert.deepEqual(errorPaths(localAction({ format: 2, accepts: { input: "image", minLength: 1 } })), ["accepts.minLength"]);
  assert.deepEqual(errorPaths(localAction({ format: 2, accepts: { input: "audio" } })), ["accepts.input"]);
});

test("a match regex is at most 200 characters and must compile", () => {
  const regex = (pattern) => localAction({ accepts: { input: "text", match: { regex: pattern } } });
  assert.deepEqual(errorPaths(regex("a".repeat(200))), []);
  assert.deepEqual(errorPaths(regex("a".repeat(201))), ["accepts.match.regex"]);
  assert.deepEqual(errorPaths(regex("(")), ["accepts.match.regex"]);
  assert.deepEqual(errorPaths(regex("")), ["accepts.match.regex"]);
  const longReplace = localAction({ steps: [{ type: "transform", op: "replace", text: "{{input}}", pattern: "b".repeat(201), replacement: "" }] });
  assert.deepEqual(errorPaths(longReplace), ["steps[0].pattern"]);
});

test("params: at most 4, unique ids, a type, and defaults that fit the type", () => {
  const param = (over) => ({ id: "lang", label: "Language", type: "select", options: ["en", "ja"], default: "en", remember: true, ...over });
  const withParams = (params) => localAction({ params });
  assert.deepEqual(errorPaths(withParams([param(), param({ id: "n", type: "number", options: undefined, default: 3 }), param({ id: "b", type: "boolean", options: undefined, default: false })])), []);
  assert.deepEqual(errorPaths(withParams(["a", "b", "c", "d", "e"].map((id) => param({ id })))), ["params"]);
  assert.deepEqual(errorPaths(withParams([param(), param()])), ["params[1].id"]);
  assert.deepEqual(errorPaths(withParams([param({ id: "1st" })])), ["params[0].id"]);
  assert.deepEqual(errorPaths(withParams([param({ type: "date" })])), ["params[0].type"]);
  assert.deepEqual(errorPaths(withParams([param({ options: [] })])), ["params[0].options", "params[0].default"]);
  assert.deepEqual(errorPaths(withParams([param({ default: "fr" })])), ["params[0].default"]);
  assert.deepEqual(errorPaths(withParams([param({ type: "text", default: "x" })])), ["params[0].options"]);
  assert.deepEqual(errorPaths(withParams([param({ type: "number", options: undefined, default: "3" })])), ["params[0].default"]);
  assert.deepEqual(errorPaths(withParams([param({ remember: 1 })])), ["params[0].remember"]);
  assert.deepEqual(errorPaths(marketAction({ params: [param()] })), ["params[0].label"]);
  assert.deepEqual(warningPaths(withParams([param({ hint: "x" })])), ["params[0].hint"]);
});

test("surfaces: known entry points, each once, and only text ones when there is text", () => {
  assert.deepEqual(errorPaths(localAction({ surfaces: ["clipboard", "hotkey", "search"] })), []);
  assert.deepEqual(errorPaths(localAction({ surfaces: ["menubar"] })), ["surfaces"]);
  assert.deepEqual(errorPaths(localAction({ surfaces: ["clipboard", "clipboard"] })), ["surfaces"]);
  assert.deepEqual(errorPaths(localAction({ surfaces: [] })), ["surfaces"]);
  const noInput = localAction({ accepts: { input: "none" }, surfaces: ["island", "clipboard", "selection"], steps: [{ type: "show", text: "hi" }] });
  assert.deepEqual(errorPaths(noInput), ["surfaces[1]", "surfaces[2]"]);
  assert.deepEqual(warningPaths(localAction({ surfaces: ["island"] })), ["surfaces[0]"]);
});

test("without surfaces, the entry points follow the input", () => {
  assert.deepEqual(surfacesOf({ accepts: { input: "text" } }), ["selection", "clipboard", "search"]);
  assert.deepEqual(surfacesOf({}), ["search", "island"]);
  assert.deepEqual(surfacesOf({ accepts: { input: "text" }, surfaces: ["hotkey"] }), ["hotkey"]);
});

test("checkActionText reads the file text, rejecting bad JSON and files over 64 KB", () => {
  assert.equal(checkActionText(JSON.stringify(marketAction())).ok, true);
  const bad = checkActionText("{ format: 1 }");
  assert.equal(bad.ok, false);
  assert.match(bad.errors[0].message, /not valid JSON/);
  const huge = checkActionText(JSON.stringify(localAction({ description: "x".repeat(MAX_ACTION_BYTES) })));
  assert.match(huge.errors[0].message, /larger than/);
  assert.equal(checkActionText(null).ok, false);
});
