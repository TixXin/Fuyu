import assert from "node:assert/strict";
import test from "node:test";
import { checkCommandViews } from "../src/commandViews.mjs";

const title = { "zh-CN": "搜书签", en: "Search bookmarks" };
const codes = (result) => result.warnings.map((issue) => `${issue.path}:${issue.code}`);

test("a view command needs ctx.commands.view in the host code, and a view needs a command with mode view", () => {
  const app = { commands: [{ id: "bookmarks.search", title, mode: "view" }, { id: "bookmarks.add", title }] };
  assert.deepEqual(codes(checkCommandViews({ app, appKey: "fuyu", sources: 'ctx.commands.view("bookmarks.search", () => ({ type: "list", sections: [] }));' })), []);
  assert.deepEqual(codes(checkCommandViews({ app, appKey: "fuyu", sources: 'ctx.commands.register("bookmarks.search", () => {});' })), ["fuyu.commands[0]:command-view-missing"]);
  assert.deepEqual(codes(checkCommandViews({ app, appKey: "fuyu", sources: 'ctx.commands.view("bookmarks.search", f);\nctx.commands . view( "bookmarks.add", f);' })), ["fuyu.commands:command-view-mode"]);
  assert.deepEqual(codes(checkCommandViews({ app: {}, appKey: "fuyu", sources: "ctx.commands.view('x.y', f);" })), ["fuyu.commands:command-view-mode"]);
});

test("a view id passed in a variable is not guessed at", () => {
  const app = { commands: [{ id: "bookmarks.search", title, mode: "view" }] };
  assert.deepEqual(codes(checkCommandViews({ app, appKey: "fuyu", sources: "for (const id of IDS) ctx.commands.view(id, provider);" })), []);
});
