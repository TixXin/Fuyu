import assert from "node:assert/strict";
import { test } from "node:test";
import {
  enqueueQuestion,
  failureOf,
  MAX_QUEUED,
  MAX_QUESTION,
  isTooLong,
  withSpoken,
  MAX_SENT_CHARACTERS,
  MAX_SENT_TURNS,
  messagesFor,
  noteFrom,
  questionOf,
  removeQueuedQuestion,
  shiftQueuedQuestion,
  todoFrom,
  truncateForEdit,
  updateQueuedQuestion,
  withPassage,
} from "../../../src/desktop/ui/features/ask/conversation.ts";
import { voiceViewOf } from "../../../src/desktop/ui/features/ask/voiceView.ts";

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
  assert.equal(questionOf("x".repeat(MAX_QUESTION + 10)).length, MAX_QUESTION + 10, "a long question is never cut without saying so");
  assert.deepEqual(["x".repeat(MAX_QUESTION), ` ${"x".repeat(MAX_QUESTION)} `, "x".repeat(MAX_QUESTION + 1)].map(isTooLong), [false, false, true]);
  assert.deepEqual([withSpoken("", "明天"), withSpoken("翻译：", "明天"), withSpoken("Translate ", "tomorrow")], ["明天", "翻译：明天", "Translate tomorrow"]);
  const queue = [{ id: 1, text: "a" }, { id: 2, text: "b" }];
  assert.deepEqual(shiftQueuedQuestion(queue, 1), { next: null, rest: queue });
  assert.deepEqual(shiftQueuedQuestion(queue, 2), { next: queue[0], rest: [queue[1]] });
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

test("follow-up queue enqueues, edits, removes, shifts in order, and respects MAX_QUEUED", () => {
  let queue = [];
  assert.equal(enqueueQuestion(queue, "   ", 1).added, false);
  for (let i = 1; i <= MAX_QUEUED; i += 1) {
    const res = enqueueQuestion(queue, ` 追问 ${i} `, i);
    assert.equal(res.added, true);
    queue = res.queue;
  }
  assert.equal(queue.length, MAX_QUEUED);
  assert.equal(enqueueQuestion(queue, "超出上限", 99).added, false);

  queue = updateQueuedQuestion(queue, 2, " 修改后的追问 2 ");
  assert.equal(queue.find((item) => item.id === 2)?.text, "修改后的追问 2");
  queue = updateQueuedQuestion(queue, 3, "   ");
  assert.equal(queue.some((item) => item.id === 3), false);

  queue = removeQueuedQuestion(queue, 4);
  assert.deepEqual(queue.map((item) => item.id), [1, 2, 5]);

  const first = shiftQueuedQuestion(queue);
  assert.deepEqual(first.next, { id: 1, text: "追问 1" });
  assert.deepEqual(first.rest.map((item) => item.id), [2, 5]);
  assert.deepEqual(shiftQueuedQuestion([]), { next: null, rest: [] });
});

test("truncateForEdit keeps turns before the edited turn and drops the edited turn and later ones", () => {
  const turns = [done(10, "第一问", "第一答"), done(11, "第二问", "第二答"), done(12, "第三问", "第三答")];
  assert.deepEqual(truncateForEdit(turns, 11).map((turn) => turn.id), [10]);
  assert.deepEqual(truncateForEdit(turns, 10), []);
  assert.deepEqual(truncateForEdit(turns, 999).map((turn) => turn.id), [10, 11, 12]);
});

test("a passage too long to send whole is cut to what still fits after the question", () => {
  assert.deepEqual(withPassage("总结一下", ""), { question: "总结一下", taken: 0 });
  const passage = "长".repeat(MAX_QUESTION + 500);
  const alone = withPassage("", passage);
  assert.equal(alone.question, passage.slice(0, MAX_QUESTION));
  assert.equal(alone.taken, MAX_QUESTION);
  const asked = withPassage(" 总结一下 ", passage);
  assert.ok(asked.question.startsWith("总结一下\n\n长"));
  assert.equal(asked.question.length, MAX_QUESTION);
  assert.equal(asked.taken, MAX_QUESTION - "总结一下\n\n".length);
  assert.equal(isTooLong(asked.question), false);
  const emoji = withPassage("", `${"a".repeat(MAX_QUESTION - 1)}😀`);
  assert.equal(emoji.question, "a".repeat(MAX_QUESTION - 1), "half a character is not sent");
  for (const whole of ["👨‍👩‍👧", "🇨🇳", "é"]) {
    const before = "a".repeat(MAX_QUESTION - whole.length + 1);
    assert.equal(withPassage("", `${before}${whole}b`).question, before, `${whole} is left out whole`);
    assert.equal(withPassage("", `${before.slice(1)}${whole}b`).question, `${before.slice(1)}${whole}`, `${whole} is kept whole when it fits`);
  }
  const flags = "🇨🇳".repeat(20);
  assert.equal(withPassage("", `${"a".repeat(MAX_QUESTION - 71)}${flags}`).question, `${"a".repeat(MAX_QUESTION - 71)}${"🇨🇳".repeat(17)}`, "a long row of flags is cut between two flags");
  assert.deepEqual(withPassage("问".repeat(MAX_QUESTION - 1), passage), { question: "问".repeat(MAX_QUESTION - 1), taken: 0 });
  assert.equal(isTooLong(withPassage("问".repeat(MAX_QUESTION + 1), passage).question), true, "a question that is too long by itself is still refused");
});
