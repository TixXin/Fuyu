import assert from "node:assert/strict";
import test from "node:test";
import { derivePlan } from "../../../src/mobile/src/ui/session/planDerive.ts";
import { planView } from "../../../src/mobile/src/ui/session/planView.ts";
import { cleanPlanText, PLAN_TEXT_MAX } from "../../../src/mobile/src/ui/session/planText.ts";
import { pairTools } from "../../../src/mobile/src/ui/session/pairTools.ts";

const DESK = "mcp__ccd_turn__update_plan";
let counter = 0;
const tool = (name, input, output, isError = false) => ({
  kind: "tool",
  name,
  input: typeof input === "string" ? input : JSON.stringify(input),
  ...(output === undefined ? {} : { result: { kind: "toolResult", output, isError, truncated: false } }),
});
const turn = (...blocks) => {
  counter += 1;
  return { id: `a${counter}`, seq: counter, role: "assistant", blocks };
};
const user = (text = "go") => {
  counter += 1;
  return { id: `u${counter}`, seq: counter, role: "user", blocks: [{ kind: "text", text }] };
};
const items = (...pairs) => pairs.map(([content, status]) => ({ content, status }));
const full = (list, extra = {}) => ({ items: list, scope: "first_task", ...extra });
const texts = (plan) => plan.steps.map((step) => step.text);
const states = (plan) => plan.steps.map((step) => step.status);
const SEVEN = items(["a", "pending"], ["b", "pending"], ["c", "pending"], ["d", "pending"], ["e", "pending"], ["f", "pending"], ["g", "pending"]);

test("TodoWrite keeps the last whole list and uses activeForm for the running step", () => {
  const first = { todos: [{ content: "one", status: "pending", activeForm: "Doing one" }] };
  const second = { todos: [{ content: "one", status: "in_progress", activeForm: "Doing one" }, { content: "two", status: "pending", activeForm: "Doing two" }] };
  const plan = derivePlan([turn(tool("TodoWrite", first, "ok")), turn(tool("TodoWrite", second, "ok"))]);
  assert.deepEqual(texts(plan), ["Doing one", "two"]);
  assert.deepEqual(states(plan), ["active", "todo"]);
  assert.equal(plan.total, 2);
  assert.equal(plan.position, 1);
});

test("Codex update_plan accepts a string argument and ignores the explanation", () => {
  const args = JSON.stringify({ explanation: "why", plan: [{ step: "x", status: "completed" }, { step: "y", status: "in_progress" }] });
  const plan = derivePlan([turn(tool("update_plan", JSON.stringify(args), "Plan updated"))]);
  assert.deepEqual(texts(plan), ["x", "y"]);
  assert.deepEqual(states(plan), ["done", "active"]);
});

test("desktop plan: a whole list then advance steps through to all done", () => {
  const messages = [turn(tool(DESK, full(SEVEN), "Plan shown (7 steps)."))];
  assert.equal(derivePlan(messages).done, 0);
  messages.push(turn(tool(DESK, { advance: true }, "Plan updated: step 1 of 7 is in progress.")));
  let plan = derivePlan(messages);
  assert.deepEqual(states(plan).slice(0, 2), ["active", "todo"]);
  assert.equal(plan.uncertain, false);
  for (let n = 2; n <= 7; n += 1) messages.push(turn(tool(DESK, { advance: true }, `Plan updated: step ${n} of 7 is in progress.`)));
  plan = derivePlan(messages);
  assert.equal(plan.position, 7);
  messages.push(turn(tool(DESK, { advance: true }, "Plan updated: every step is done.")));
  plan = derivePlan(messages);
  assert.equal(plan.allDone, true);
  assert.equal(plan.done, 7);
  assert.equal(plan.uncertain, false);
});

test("desktop plan: done and start use one-based numbers and ignore out of range ones", () => {
  const plan = derivePlan([
    turn(tool(DESK, full(SEVEN), "Plan shown (7 steps).")),
    turn(tool(DESK, { done: [1, 2, 0, 99], start: 3 }, "Plan updated: step 3 of 7 is in progress.")),
  ]);
  assert.deepEqual(states(plan).slice(0, 4), ["done", "done", "active", "todo"]);
  assert.equal(plan.done, 2);
});

test("desktop plan: two steps can run at once", () => {
  const plan = derivePlan([
    turn(tool(DESK, full(SEVEN), "Plan shown (7 steps).")),
    turn(tool(DESK, { done: [1], start: 2 }, "Plan updated: step 2 of 7 is in progress.")),
    turn(tool(DESK, { start: 4 }, "Plan updated: steps 2, 4 of 7 are in progress.")),
  ]);
  assert.deepEqual(plan.current, [2, 4]);
  assert.equal(plan.uncertain, false);
});

test("desktop plan: a rejected call does not change the list and a call without a result still applies", () => {
  const base = turn(tool(DESK, full(SEVEN), "Plan shown (7 steps)."));
  const rejected = derivePlan([base, turn(tool(DESK, { advance: true }, "scope is required", true))]);
  assert.equal(rejected.current.length, 0);
  const pending = derivePlan([base, turn(tool(DESK, { advance: true }))]);
  assert.deepEqual(pending.current, [1]);
});

test("desktop plan: an increment with no whole list before it only knows the progress", () => {
  const plan = derivePlan([turn(tool(DESK, { advance: true }, "Plan updated: step 3 of 7 is in progress."))]);
  assert.equal(plan.steps, null);
  assert.equal(plan.partial, true);
  assert.equal(plan.total, 7);
  assert.equal(plan.position, 3);
  assert.equal(derivePlan([turn(tool(DESK, { advance: true }))]), null);
});

test("desktop plan: when the result disagrees with the folded list the result wins and the plan is marked uncertain", () => {
  const plan = derivePlan([
    turn(tool(DESK, full(items(["a", "pending"], ["b", "pending"])), "Plan shown (2 steps).")),
    turn(tool(DESK, { advance: true }, "Plan updated: step 5 of 9 is in progress.")),
  ]);
  assert.equal(plan.uncertain, true);
  assert.equal(plan.total, 9);
  assert.equal(plan.position, 5);
});

test("a later whole list clears earlier doubt", () => {
  const plan = derivePlan([
    turn(tool(DESK, { advance: true }, "Plan updated: step 5 of 9 is in progress.")),
    turn(tool(DESK, full(SEVEN), "Plan shown (7 steps).")),
  ]);
  assert.equal(plan.partial, false);
  assert.equal(plan.uncertain, false);
  assert.equal(plan.total, 7);
});

test("TaskCreate takes numbers from the result text and falls back to creation order; TaskUpdate supports three id names and delete", () => {
  const plan = derivePlan([
    turn(tool("TaskCreate", { subject: "first" }, "Task #7 created successfully")),
    turn(tool("TaskCreate", { subject: "second" }, "created")),
    turn(tool("TaskCreate", { subject: "third", activeForm: "Doing third" })),
    turn(tool("TaskUpdate", { taskId: "7", status: "completed" }, "Updated task #7")),
    turn(tool("TaskUpdate", { id: 2, status: "in_progress" }, "ok")),
    turn(tool("TaskUpdate", { task_id: "3", status: "deleted" }, "ok")),
    turn(tool("TaskUpdate", { taskId: "99", status: "completed" }, "ok")),
  ]);
  assert.deepEqual(texts(plan), ["first", "second"]);
  assert.deepEqual(states(plan), ["done", "active"]);
});

test("TaskUpdate with a failed result is skipped", () => {
  const plan = derivePlan([turn(tool("TaskCreate", { subject: "s" }, "Task #1 created")), turn(tool("TaskUpdate", { taskId: "1", status: "completed" }, "no such task", true))]);
  assert.deepEqual(states(plan), ["todo"]);
});

test("Cursor TodoWrite merges by id when merge is true and replaces when it is false", () => {
  const first = { merge: false, todos: [{ id: "a", content: "A", status: "pending" }, { id: "b", content: "B", status: "pending" }] };
  const merged = { merge: true, todos: [{ id: "a", content: "A", status: "completed" }, { id: "c", content: "C", status: "pending" }] };
  let plan = derivePlan([turn(tool("TodoWrite", first, "ok")), turn(tool("TodoWrite", merged, "ok"))]);
  assert.deepEqual(texts(plan), ["A", "B", "C"]);
  assert.deepEqual(states(plan), ["done", "todo", "todo"]);
  plan = derivePlan([turn(tool("TodoWrite", merged, "ok")), turn(tool("TodoWrite", { merge: false, todos: [{ id: "z", content: "Z", status: "pending" }] }, "ok"))]);
  assert.deepEqual(texts(plan), ["Z"]);
});

test("Antigravity steps may be a list or a string and can fail", () => {
  const list = { steps: [{ title: "a", status: "done" }, { title: "b", status: "failed" }, { title: "c", status: "in_progress" }] };
  assert.deepEqual(states(derivePlan([turn(tool("update_steps", list, "ok"))])), ["done", "failed", "active"]);
  const text = { steps: JSON.stringify(list.steps) };
  assert.deepEqual(states(derivePlan([turn(tool("update_steps", text, "ok"))])), ["done", "failed", "active"]);
});

test("Gemini write_todos knows cancelled and blocked", () => {
  const plan = derivePlan([turn(tool("write_todos", { todos: [{ description: "a", status: "cancelled" }, { description: "b", status: "blocked" }, { description: "c", status: "pending" }] }, "ok"))]);
  assert.deepEqual(states(plan), ["skipped", "blocked", "todo"]);
});

test("update_focus, wrap_up, TaskList and CreatePlan never change the list", () => {
  const base = turn(tool("TodoWrite", { todos: [{ content: "a", status: "pending" }] }, "ok"));
  const plan = derivePlan([base, turn(tool("update_focus", { focus: "x" }, "ok")), turn(tool("mcp__ccd_turn__wrap_up", { recap: "r" }, "ok")), turn(tool("TaskList", {}, "ok")), turn(tool("CreatePlan", { plan: "p", todos: [] }, "ok"))]);
  assert.deepEqual(texts(plan), ["a"]);
  assert.equal(derivePlan([turn(tool("update_focus", { focus: "x" }, "ok"))]), null);
});

test("a truncated or broken argument neither crashes nor changes the list", () => {
  const good = turn(tool("TodoWrite", { todos: [{ content: "a", status: "pending" }] }, "ok"));
  const cut = `{"todos":[{"content":"zzzz","status":"pen\n...[truncated]`;
  for (const bad of [cut, "not json", "[1,2]", "null", "", "{\"todos\":5}"]) {
    const plan = derivePlan([good, turn(tool("TodoWrite", bad, "ok"))]);
    assert.deepEqual(texts(plan), ["a"]);
  }
  assert.equal(derivePlan([turn(tool("TodoWrite", cut, "ok"))]), null);
  assert.equal(derivePlan([good, turn(tool("TodoWrite", cut, "ok"))]).uncertain, true);
});

test("an oversized argument is refused before it is parsed", () => {
  const huge = JSON.stringify({ todos: Array.from({ length: 5000 }, (_, index) => ({ content: `step ${index}`, status: "pending" })) });
  assert.equal(derivePlan([turn(tool("TodoWrite", huge, "ok"))]), null);
});

test("text is cleaned: whitespace folded, hidden and direction characters made visible, length capped, empty ones stay empty", () => {
  assert.equal(cleanPlanText("  a\n\tb   c  "), "a b c");
  assert.equal(cleanPlanText("a\u200bb"), "a⟦U+200B⟧b");
  assert.equal(cleanPlanText("a\u202eb"), "a⟦U+202E⟧b");
  assert.equal(cleanPlanText("a\u2066b\u2069"), "a⟦U+2066⟧b⟦U+2069⟧");
  assert.equal(cleanPlanText("a\u0007b"), "a⟦U+0007⟧b");
  assert.equal(cleanPlanText(" \n "), "");
  assert.equal(cleanPlanText(42), "");
  const long = cleanPlanText("x".repeat(5000));
  assert.ok(long.length <= PLAN_TEXT_MAX + 1);
  assert.ok(long.endsWith("…"));
  const emoji = cleanPlanText("😀".repeat(500));
  assert.ok(!/[\ud800-\udbff]$/.test(emoji.replace(/…$/, "")));
});

test("step texts in the folded list are cleaned and at most 200 steps are kept", () => {
  const todos = Array.from({ length: 300 }, (_, index) => (index === 0 ? "a\u202eb\nc" : `s${index}`));
  const plan = derivePlan([turn(tool("TodoWrite", { todos }, "ok"))]);
  assert.equal(plan.total, 200);
  assert.equal(plan.steps[0].text, "a⟦U+202E⟧b c");
});

test("visibility: a plan from the latest turn shows, an unfinished one from before shows only while running, a finished one from before hides", () => {
  const unfinished = { todos: [{ content: "a", status: "completed" }, { content: "b", status: "in_progress" }] };
  const finished = { todos: [{ content: "a", status: "completed" }, { content: "b", status: "completed" }] };
  const sameTurn = [user(), turn(tool("TodoWrite", unfinished, "ok"))];
  assert.equal(planView(derivePlan(sameTurn), false).mode, "stopped");
  assert.equal(planView(derivePlan(sameTurn), true).mode, "running");
  const later = [...sameTurn, user("again"), turn({ kind: "text", text: "hm" })];
  assert.equal(planView(derivePlan(later), true).mode, "running");
  assert.equal(planView(derivePlan(later), false), null);
  const doneNow = [user(), turn(tool("TodoWrite", finished, "ok"))];
  assert.equal(planView(derivePlan(doneNow), false).mode, "done");
  assert.equal(planView(derivePlan([...doneNow, user("next")]), true), null);
  assert.equal(planView(null, true), null);
  assert.equal(planView(derivePlan([user(), turn({ kind: "text", text: "hi" })]), true), null);
});

test("a new plan in the next turn shows again", () => {
  const finished = { todos: [{ content: "a", status: "completed" }] };
  const next = { todos: [{ content: "b", status: "pending" }] };
  const messages = [user(), turn(tool("TodoWrite", finished, "ok")), user("more"), turn(tool("TodoWrite", next, "ok"))];
  assert.equal(planView(derivePlan(messages), true).total, 1);
});

test("the view says what a collapsed bar needs", () => {
  const messages = [user(), turn(tool("TodoWrite", { todos: [{ content: "a", status: "completed" }, { content: "b", status: "in_progress", activeForm: "Doing b" }, { content: "c", status: "pending" }] }, "ok"))];
  const view = planView(derivePlan(messages), true);
  assert.equal(view.position, 2);
  assert.equal(view.total, 3);
  assert.equal(view.currentText, "Doing b");
  assert.equal(view.moreActive, 0);
  assert.equal(view.known, true);
});

test("only the first 50 steps are shown and the rest are counted", () => {
  const todos = Array.from({ length: 80 }, (_, index) => ({ content: `s${index}`, status: "pending" }));
  const view = planView(derivePlan([user(), turn(tool("TodoWrite", { todos }, "ok"))]), true);
  assert.equal(view.rows.length, 50);
  assert.equal(view.hiddenRows, 30);
});

test("paired tool calls from real transcript blocks fold the same way", () => {
  const messages = pairTools([
    { id: "m1", seq: 1, role: "assistant", blocks: [{ kind: "toolUse", callId: "c1", name: DESK, input: JSON.stringify(full(SEVEN)) }] },
    { id: "m2", seq: 2, role: "user", blocks: [{ kind: "toolResult", callId: "c1", output: "Plan shown (7 steps).", isError: false, truncated: false }] },
    { id: "m3", seq: 3, role: "assistant", blocks: [{ kind: "toolUse", callId: "c2", name: DESK, input: '{"advance":true}' }] },
  ]);
  assert.deepEqual(derivePlan(messages).current, [1]);
});

test("2000 messages fold quickly", () => {
  const messages = [];
  for (let index = 0; index < 2000; index += 1) {
    messages.push(index % 10 === 0 ? turn(tool(DESK, index === 0 ? full(SEVEN) : { advance: true }, "Plan updated: step 1 of 7 is in progress.")) : turn({ kind: "text", text: "x" }));
  }
  const started = performance.now();
  derivePlan(messages);
  assert.ok(performance.now() - started < 50);
});
