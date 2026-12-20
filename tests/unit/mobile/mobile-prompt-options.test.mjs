import assert from "node:assert/strict";
import { test } from "node:test";
import { effortChoices, fitChoice, isSafeModel, modelChoices, permissionChoices, promptParams, rememberChoice, rememberedChoice } from "../../../src/mobile/src/core/promptOptions.ts";

test("effort choices come only from a session that can switch effort", () => {
  assert.deepEqual(effortChoices(null), []);
  assert.deepEqual(effortChoices({ canSwitchEffort: false, effortOptions: ["low"] }), []);
  assert.deepEqual(effortChoices({ canSwitchEffort: true, effortOptions: ["low", "--evil", "high", "a b"] }), ["low", "high"]);
});

test("model choices list seen models newest first, then the Claude aliases", () => {
  assert.deepEqual(modelChoices({ channel: "tmux" }, ["claude-opus-5-5"]), []);
  assert.deepEqual(modelChoices({ channel: "claude-cli" }, ["claude-sonnet-5-5", undefined, "claude-opus-5-5", "claude-sonnet-5-5", "-x"]), [
    "claude-sonnet-5-5",
    "claude-opus-5-5",
    "opus",
    "sonnet",
    "haiku",
  ]);
  assert.deepEqual(modelChoices({ channel: "codex-cli" }, ["gpt-5-codex"]), ["gpt-5-codex"]);
});

test("model names are checked like the desktop does", () => {
  assert.equal(isSafeModel("claude-opus-5-5"), true);
  assert.equal(isSafeModel("openai/gpt:5.1"), true);
  assert.equal(isSafeModel("--model"), false);
  assert.equal(isSafeModel("rm -rf"), false);
  assert.equal(isSafeModel("x".repeat(129)), false);
});

test("a choice the session no longer offers is dropped before sending", () => {
  const choice = { effort: "max", model: "opus" };
  assert.deepEqual(fitChoice(choice, ["low", "high"], ["opus"]), { model: "opus" });
  assert.deepEqual(promptParams({ provider: "claude", sessionId: "a1" }, "hi", fitChoice(choice, ["max"], [])), { provider: "claude", sessionId: "a1", text: "hi", effort: "max" });
  assert.deepEqual(promptParams({ provider: "claude", sessionId: "a1" }, "hi", {}), { provider: "claude", sessionId: "a1", text: "hi" });
});

test("the choice is remembered per session", () => {
  rememberChoice("claude", "a1", { effort: "high" });
  assert.deepEqual(rememberedChoice("claude", "a1"), { effort: "high" });
  assert.deepEqual(rememberedChoice("claude", "a2"), {});
});

test("permission modes come from the session, in a fixed order, and never include skipping every check", () => {
  assert.deepEqual(permissionChoices(null), []);
  assert.deepEqual(permissionChoices({ permissionModes: ["plan", "bypassPermissions", "default", "acceptEdits"] }), ["default", "acceptEdits", "plan"]);
  const choice = fitChoice({ permission: "bypassPermissions" }, [], [], ["default", "plan"]);
  assert.deepEqual(choice, {});
  assert.deepEqual(promptParams({ provider: "claude", sessionId: "a1" }, "hi", fitChoice({ permission: "plan" }, [], [], ["default", "plan"])), { provider: "claude", sessionId: "a1", text: "hi", permissionMode: "plan" });
});

test("a reply that brings Claude to the front carries the phone's consent, others do not", () => {
  const ref = { provider: "claudeCode", sessionId: "cli-1" };
  assert.equal(promptParams(ref, "hi", {}, { bringsToFront: true }).allowForegroundFallback, true);
  assert.equal("allowForegroundFallback" in promptParams(ref, "hi", {}, { channel: "tmux" }), false);
  assert.equal("allowForegroundFallback" in promptParams(ref, "hi", {}), false);
});
