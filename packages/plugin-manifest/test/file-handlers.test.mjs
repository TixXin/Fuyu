import assert from "node:assert/strict";
import { test } from "node:test";
import { fileHandlersOf, isDangerousExtension, manifestSchema, validateManifest } from "@fuyu/plugin-manifest";
import { withApp } from "./fixtures.mjs";

const issues = (result, key) => result[key].map((issue) => `${issue.path}:${issue.code}`);
const handler = (change = () => {}) => {
  const value = { id: "compress", title: { "zh-CN": "压缩图片", en: "Compress images" }, extensions: ["png", "jpg"], command: "images.compress", multiple: true };
  change(value);
  return value;
};
const withHandlers = (list) => withApp((app) => {
  app.commands = [...app.commands, { id: "images.compress", title: { "zh-CN": "压缩", en: "Compress" } }, { id: "images.view", title: { "zh-CN": "看", en: "View" }, mode: "view" }];
  app.fileHandlers = list;
});

test("a handler that points at a run command with plain extensions passes", () => {
  const result = validateManifest(withHandlers([handler()]));
  assert.deepEqual(issues(result, "errors"), []);
  assert.deepEqual(fileHandlersOf(result.app), [{ id: "compress", title: { "zh-CN": "压缩图片", en: "Compress images" }, command: "images.compress", extensions: ["png", "jpg"], multiple: true }]);
});

test("a handler needs a command of this plugin that runs, not shows a view", () => {
  const result = validateManifest(withHandlers([handler((item) => (item.command = "nope")), handler((item) => ((item.id = "view"), (item.command = "images.view")))]));
  assert.deepEqual(issues(result, "errors"), ["fuyu.fileHandlers[0].command:file-handler-command", "fuyu.fileHandlers[1].command:file-handler-command"]);
});

test("extensions must be lowercase without the dot, and programs are refused", () => {
  const result = validateManifest(withHandlers([handler((item) => (item.extensions = [".png", "JPG", "bat", "lnk", "sh"])), handler((item) => ((item.id = "empty"), (item.extensions = [])))]));
  assert.deepEqual(issues(result, "errors"), [
    "fuyu.fileHandlers[0].extensions[0]:file-handler-extension",
    "fuyu.fileHandlers[0].extensions[1]:file-handler-extension",
    "fuyu.fileHandlers[0].extensions[2]:file-handler-dangerous",
    "fuyu.fileHandlers[0].extensions[3]:file-handler-dangerous",
    "fuyu.fileHandlers[0].extensions[4]:file-handler-dangerous",
    "fuyu.fileHandlers[1].extensions:file-handler-extension",
  ]);
  assert.equal(isDangerousExtension(".EXE"), true);
  assert.equal(isDangerousExtension("png"), false);
});

test("at most 32 extensions, 8 handlers, and handler ids are unique", () => {
  const many = Array.from({ length: 33 }, (_, at) => `e${at}`);
  assert.deepEqual(issues(validateManifest(withHandlers([handler((item) => (item.extensions = many))])), "errors"), ["fuyu.fileHandlers[0].extensions:file-handler-extension"]);
  const nine = Array.from({ length: 9 }, (_, at) => handler((item) => (item.id = `h${at}`)));
  assert.deepEqual(issues(validateManifest(withHandlers(nine)), "errors"), ["fuyu.fileHandlers:too-many"]);
  assert.deepEqual(issues(validateManifest(withHandlers([handler(), handler()])), "errors"), ["fuyu.fileHandlers[1].id:duplicate"]);
});

test("titles need both languages and multiple must be a boolean", () => {
  const result = validateManifest(withHandlers([handler((item) => ((item.title = { en: "x" }), (item.multiple = "yes")))]));
  assert.deepEqual(issues(result, "errors"), ["fuyu.fileHandlers[0].title.zh-CN:required", "fuyu.fileHandlers[0].multiple:type"]);
});

test("the JSON schema knows the field", () => {
  const field = manifestSchema().properties.fuyu.properties.fileHandlers;
  assert.equal(field.maxItems, 8);
  assert.deepEqual(field.items.required, ["id", "title", "extensions", "command"]);
});

test("fileHandlersOf leaves out what is not usable", () => {
  assert.deepEqual(fileHandlersOf({}), []);
  assert.deepEqual(fileHandlersOf({ fileHandlers: [null, { id: "a", command: "c", extensions: ["png", "exe", 3] }] }), [{ id: "a", title: {}, command: "c", extensions: ["png"], multiple: false }]);
});
