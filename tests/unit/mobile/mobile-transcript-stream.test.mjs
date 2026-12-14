import assert from "node:assert/strict";
import test from "node:test";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import {
  applyStreamEvent,
  isStreamEvent,
  nextStreamShown,
  reconcileStreamDraft,
  shouldDropStaleDraft,
} from "../../../src/mobile/src/ui/session/transcriptStream.ts";
import { deriveWorkingActivity, workingVerbKey } from "../../../src/mobile/src/ui/session/workingActivity.ts";

const user = (id, seq, text, timestamp) => ({ id, seq, role: "user", blocks: [{ kind: "text", text }], ...(timestamp !== undefined ? { timestamp } : {}) });
const assistant = (id, seq, blocks, timestamp) => ({ id, seq, role: "assistant", blocks, ...(timestamp !== undefined ? { timestamp } : {}) });
const toolResultMsg = (id, seq, callId, output = "ok") => ({ id, seq, role: "tool", blocks: [{ kind: "toolResult", callId, output, isError: false, truncated: false }] });
const streamEvent = (overrides) => ({
  provider: "claudeCode",
  sessionId: "s1",
  streamId: "st-1",
  phase: "delta",
  seq: 1,
  ...overrides,
});

test("isStreamEvent validates required fields and rejects malformed payloads", () => {
  assert.equal(isStreamEvent(null), false);
  assert.equal(isStreamEvent({}), false);
  assert.equal(isStreamEvent({ provider: "claudeCode", sessionId: "s1", streamId: "st", phase: "unknown", seq: 1 }), false);
  assert.equal(isStreamEvent({ provider: "claudeCode", sessionId: "s1", streamId: "st", phase: "delta", seq: -1 }), false);
  assert.equal(isStreamEvent(streamEvent({ text: "hi" })), true);
});

test("stream deltas append in seq order, ignore stale or duplicate seq, and support replace mode for redaction", () => {
  let draft = applyStreamEvent(null, streamEvent({ seq: 1, text: "Hello", baseSeq: 10 }), 8, 1000);
  assert.equal(draft?.anchorSeq, 10);
  assert.equal(draft?.text, "Hello");

  draft = applyStreamEvent(draft, streamEvent({ seq: 1, text: "dup" }), 10, 1050);
  assert.equal(draft?.text, "Hello");

  draft = applyStreamEvent(draft, streamEvent({ seq: 2, text: " world", thinking: "checking" }), 10, 1100);
  assert.equal(draft?.text, "Hello world");
  assert.equal(draft?.thinking, "checking");

  draft = applyStreamEvent(draft, streamEvent({ seq: 3, text: "API_KEY=[REDACTED]", mode: "replace" }), 10, 1200);
  assert.equal(draft?.text, "API_KEY=[REDACTED]");
  assert.equal(draft?.thinking, "checking");
});

test("abort clears only the matching streamId and empty done produces no lingering bubble", () => {
  const draft = applyStreamEvent(null, streamEvent({ streamId: "st-1", seq: 1, text: "partial" }), 5, 1000);
  assert.equal(applyStreamEvent(draft, streamEvent({ streamId: "st-other", phase: "abort", seq: 2 }), 5, 1100), draft);
  assert.equal(applyStreamEvent(draft, streamEvent({ streamId: "st-1", phase: "abort", seq: 2 }), 5, 1100), null);
  assert.equal(applyStreamEvent(null, streamEvent({ streamId: "st-2", phase: "done", seq: 1, text: "   " }), 5, 1200), null);
});

test("formal assistant message replaces the stream draft without duplicating or re-animating", () => {
  const d1 = applyStreamEvent(null, streamEvent({ seq: 1, text: "Fixing the bug", messageId: "m-final" }), 4, 1000);
  const byId = reconcileStreamDraft(d1, [assistant("m-final", 5, [{ kind: "text", text: "Fixing the bug now." }])]);
  assert.equal(byId.draft, null);
  assert.deepEqual(byId.replacedIds, ["m-final"]);

  const d2 = applyStreamEvent(null, streamEvent({ seq: 1, text: "Step one" }), 4, 1000);
  const oldMsg = reconcileStreamDraft(d2, [assistant("m-old", 4, [{ kind: "text", text: "Step one" }])]);
  assert.equal(oldMsg.draft, d2);
  assert.deepEqual(oldMsg.replacedIds, []);

  const prefixMatch = reconcileStreamDraft(d2, [assistant("m-new", 5, [{ kind: "text", text: "Step one, done." }])]);
  assert.equal(prefixMatch.draft, null);
  assert.deepEqual(prefixMatch.replacedIds, ["m-new"]);

  const doneDraft = applyStreamEvent(d2, streamEvent({ seq: 2, phase: "done" }), 4, 1100);
  const doneReplaced = reconcileStreamDraft(doneDraft, [assistant("m-6", 6, [{ kind: "text", text: "Completely rewritten final text." }])]);
  assert.equal(doneReplaced.draft, null);
  assert.deepEqual(doneReplaced.replacedIds, ["m-6"]);
});

test("stale or completed drafts drop once the session stops working", () => {
  const activeDelta = applyStreamEvent(null, streamEvent({ seq: 1, text: "hi" }), 1, 10_000);
  const doneDraft = applyStreamEvent(activeDelta, streamEvent({ seq: 2, phase: "done" }), 1, 10_100);
  assert.equal(shouldDropStaleDraft(activeDelta, true, 20_000), false);
  assert.equal(shouldDropStaleDraft(doneDraft, true, 20_000), false);
  assert.equal(shouldDropStaleDraft(doneDraft, false, 10_200), true);
  assert.equal(shouldDropStaleDraft(activeDelta, false, 11_000), false);
  assert.equal(shouldDropStaleDraft(activeDelta, false, 13_500), true);
});

test("nextStreamShown respects reduced motion and advances smoothly without splitting surrogate pairs", () => {
  assert.equal(nextStreamShown("hello world", 2, true), 11);
  assert.equal(nextStreamShown("short", 10, false), 5);
  const emoji = "a😀b😀c";
  let shown = 0;
  for (let step = 0; step < 10 && shown < emoji.length; step += 1) {
    shown = nextStreamShown(emoji, shown, false);
    const tail = emoji.charCodeAt(shown - 1);
    assert.equal(tail >= 0xd800 && tail <= 0xdbff, false);
  }
  assert.equal(shown, emoji.length);
});

test("working activity returns null when idle or when a live stream draft is already shown", () => {
  const msgs = [user("u1", 1, "check", 1000)];
  assert.equal(deriveWorkingActivity({ working: false, messages: msgs, turnStartedAt: 1000, hasStreamDraft: false, now: 6000 }), null);
  assert.equal(deriveWorkingActivity({ working: true, messages: msgs, turnStartedAt: 1000, hasStreamDraft: true, now: 6000 }), null);
});

test("working activity surfaces the active tool, completed latest tool, and honest elapsed time without fabricating", () => {
  const runningToolMsgs = [
    user("u1", 1, "old turn", 1000),
    assistant("a1", 2, [{ kind: "toolUse", callId: "c-old", name: "Read", input: '{"file_path":"/old.ts"}' }], 2000),
    toolResultMsg("t1", 3, "c-old"),
    user("u2", 4, "run tests", 10_000),
    assistant("a2", 5, [{ kind: "toolUse", callId: "c-new", name: "Bash", input: '{"command":"pnpm test"}' }], 12_000),
  ];
  const active = deriveWorkingActivity({ working: true, messages: runningToolMsgs, turnStartedAt: 10_000, hasStreamDraft: false, now: 25_000 });
  assert.equal(active?.toolRunning, true);
  assert.equal(active?.tool?.verb, "toolRan");
  assert.equal(active?.tool?.target, "pnpm test");
  assert.deepEqual(active?.elapsed, { minutes: 0, seconds: 15 });

  const afterToolMsgs = [...runningToolMsgs, toolResultMsg("t2", 6, "c-new", "passed")];
  const after = deriveWorkingActivity({ working: true, messages: afterToolMsgs, hasStreamDraft: false, now: 75_000 });
  assert.equal(after?.toolRunning, false);
  assert.equal(after?.tool?.verb, "toolRan");
  assert.equal(after?.startedAt, 10_000);
  assert.deepEqual(after?.elapsed, { minutes: 1, seconds: 5 });

  const noToolsNoTime = deriveWorkingActivity({
    working: true,
    messages: [user("u1", 1, "think")],
    hasStreamDraft: false,
    now: 50_000,
  });
  assert.equal(noToolsNoTime?.tool, null);
  assert.equal(noToolsNoTime?.toolRunning, false);
  assert.equal(noToolsNoTime?.startedAt, null);
  assert.equal(noToolsNoTime?.elapsed, null);
});

test("every mapped working verb key exists in both zh and en locales", () => {
  for (const verb of ["toolRan", "toolRead", "toolEdited", "toolWrote", "toolSearched", "toolFetched", "toolWebSearched", "toolAgent", "toolTodos", "toolListed"]) {
    const key = workingVerbKey(verb);
    assert.ok(key, verb);
    assert.ok(zh[key], key);
    assert.ok(en[key], key);
  }
  assert.equal(workingVerbKey(null), null);
});

test("L-45: working elapsed copy clearly refers to the current turn in both zh and en", () => {
  assert.match(zh.workingElapsed, /这一轮/);
  assert.match(zh.workingElapsed, /\{time\}/);
  assert.match(en.workingElapsed, /this turn/i);
  assert.match(en.workingElapsed, /\{time\}/);
});
