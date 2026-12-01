import assert from "node:assert/strict";
import { test } from "node:test";
import { failureOf, MAX_QUESTION, MAX_SENT_CHARACTERS, MAX_SENT_TURNS, messagesFor, noteFrom, questionOf, todoFrom } from "../../src/features/ask/conversation.ts";
import { voiceViewOf } from "../../src/features/ask/voiceView.ts";

const done = (id, question, answer) => ({ id, question, answer, state: "done", failure: null });

test("a follow-up sends the earlier answered turns in order, without failed or unanswered ones", () => {
  const turns = [
    done(1, "什么是 RAG", "检索增强生成"),
    { id: 2, question: "坏掉的", answer: "", state: "failed", failure: { kind: "aiOff" } },
    done(3, "举个例子", "  "),
    done(4, "再短点", "查资料再回答"),
  ];
  const { messages, trimmed } = messagesFor(turns, "英文怎么说");
  assert.deepEqual(messages, [
    { role: "user", text: "什么是 RAG" },
    { role: "assistant", text: "检索增强生成" },
    { role: "user", text: "再短点" },
    { role: "assistant", text: "查资料再回答" },
    { role: "user", text: "英文怎么说" },
  ]);
  assert.equal(trimmed, false);
});

test("a long chat drops its oldest turns so the request stays inside the Rust limits", () => {
  const many = Array.from({ length: 30 }, (_, index) => done(index, `q${index}`, `a${index}`));
  const byTurns = messagesFor(many, "last");
  assert.equal(byTurns.trimmed, true);
  assert.ok(byTurns.messages.length <= MAX_SENT_TURNS + 1, String(byTurns.messages.length));
  assert.ok(byTurns.messages.length <= 40);
  assert.deepEqual(byTurns.messages.at(-3), { role: "user", text: "q29" });
  assert.equal(byTurns.messages[0].role, "user");

  const big = "字".repeat(6000);
  const byText = messagesFor([done(1, "first", big), done(2, "second", big), done(3, "third", big)], "now");
  const sent = byText.messages.reduce((total, message) => total + message.text.length, 0);
  assert.ok(sent <= MAX_SENT_CHARACTERS, String(sent));
  assert.ok(sent <= 20_000);
  assert.deepEqual(byText.messages.map((message) => message.text.slice(0, 6)), ["second", big.slice(0, 6), "third", big.slice(0, 6), "now"]);
  assert.equal(byText.trimmed, true);
});

test("a question is trimmed and cut at the box limit", () => {
  assert.equal(questionOf("  hi \n"), "hi");
  assert.equal(questionOf("x".repeat(MAX_QUESTION + 10)).length, MAX_QUESTION);
  assert.equal(questionOf("   "), "");
});

test("errors become the setup guide, the switched-off notice or the engine's own wording", () => {
  assert.deepEqual(failureOf({ code: "no-secret" }), { kind: "notConfigured" });
  assert.deepEqual(failureOf({ code: "no-address" }), { kind: "notConfigured" });
  assert.deepEqual(failureOf({ code: "not-ready" }), { kind: "aiOff" });
  const engine = failureOf({ code: "engine-failed", message: "401", data: { reason: "translation.status", args: { status: 401 } } });
  assert.deepEqual(engine, { kind: "failed", error: { code: "translation.status", message: "401", args: { status: 401 }, detail: undefined } });
  const plain = new Error("boom");
  assert.deepEqual(failureOf(plain), { kind: "failed", error: plain });
});

test("saving an answer as a to-do uses its first line as the title and keeps the rest as the note", () => {
  assert.deepEqual(todoFrom("买牛奶"), { title: "买牛奶" });
  assert.deepEqual(todoFrom("## **准备周会**\n- 收集进度\n- 订会议室"), { title: "准备周会", note: "## **准备周会**\n- 收集进度\n- 订会议室" });
  assert.deepEqual(todoFrom("1. `npm test` 先跑\n2. 再提交").title, "npm test 先跑");
  const long = todoFrom("长".repeat(300));
  assert.equal(long.title.length, 120);
  assert.ok(long.title.endsWith("…"));
  assert.equal(long.note.length, 300);
  assert.equal(todoFrom("x\n".repeat(800)).note.length, 1000);
  assert.equal(todoFrom("  \n "), null);
  assert.equal(noteFrom(" 问 ", " 答 \n"), "问\n答");
});

test("only recordings started by quick ask reach it, and an empty one asks to try again", () => {
  assert.equal(voiceViewOf({ phase: "recording", startedAtMs: 1, limitSeconds: 120 }), "ignore");
  assert.equal(voiceViewOf({ phase: "result", text: "hi" }), "ignore");
  assert.equal(voiceViewOf({ phase: "idle" }), null);
  assert.deepEqual(voiceViewOf({ phase: "recording", startedAtMs: 1, limitSeconds: 120, purpose: "ask" }), { kind: "recording" });
  assert.deepEqual(voiceViewOf({ phase: "transcribing", purpose: "ask" }), { kind: "transcribing" });
  assert.equal(voiceViewOf({ phase: "result", text: " 明天几点开会 ", purpose: "ask" }), "text");
  assert.deepEqual(voiceViewOf({ phase: "result", text: "  ", purpose: "ask" }), { kind: "empty" });
  const error = { code: "voiceInput.noModel", message: "x" };
  assert.deepEqual(voiceViewOf({ phase: "failed", error, purpose: "ask" }), { kind: "error", error });
});
