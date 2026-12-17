import assert from "node:assert/strict";
import test from "node:test";
import { destructiveConfirm, needsConfirm } from "../../../src/mobile/src/ui/computer/destructiveAction.ts";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";

const call = { kind: "callback", action: "wipe" };

test("an action the plugin marked destructive asks first, unless it only opens a link", () => {
  assert.equal(needsConfirm({ destructive: true, dispatch: call }), true);
  assert.equal(needsConfirm({ destructive: true, dispatch: { kind: "command", command: "x" } }), true);
  assert.equal(needsConfirm({ destructive: true, dispatch: { kind: "openUrl", url: "https://example.com" } }), false);
});

test("ordinary actions run straight away", () => {
  assert.equal(needsConfirm({ dispatch: call }), false);
  assert.equal(needsConfirm({ destructive: false, dispatch: call }), false);
  assert.equal(needsConfirm({ destructive: "yes", dispatch: call }), false);
});

test("the confirm names the action and has its own plain wording in both languages", () => {
  for (const table of [zh, en]) {
    const text = destructiveConfirm((key, params) => table[key].replace(/\{(\w+)\}/g, (_, name) => String(params?.[name] ?? "")), "Clear cache");
    assert.match(text.title, /Clear cache/);
    assert.ok(text.body.length > 8 && text.ok.length > 0 && text.cancel.length > 0);
    assert.doesNotMatch(text.body, /destructive|callback|dispatch/i);
  }
});
