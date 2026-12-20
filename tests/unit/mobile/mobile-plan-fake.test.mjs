import assert from "node:assert/strict";
import test from "node:test";
import { PLAN_SESSION_IDS, planSessions, planTranscript, runPlan } from "../../../scripts/mobile/fake-desktop/plan.mjs";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { pairTools } from "../../../src/mobile/src/ui/session/pairTools.ts";
import { derivePlan } from "../../../src/mobile/src/ui/session/planDerive.ts";
import { planView } from "../../../src/mobile/src/ui/session/planView.ts";

const NOW = 1_800_000_000_000;
const planOf = (id, last) => {
  const all = planTranscript(id, NOW);
  return derivePlan(pairTools(last ? all.slice(-last) : all));
};

test("the plan scenario lists every session it has a transcript for", () => {
  assert.deepEqual(planSessions(NOW).map((item) => item.sessionId), PLAN_SESSION_IDS);
  for (const id of PLAN_SESSION_IDS) assert.ok(planTranscript(id, NOW).length > 0, id);
  assert.equal(planTranscript("s-other", NOW), null);
});

test("each scenario session folds to what its title says", () => {
  const desk = planOf("s-plan-desk");
  assert.equal(`${desk.position}/${desk.total}`, "3/7");
  assert.equal(desk.steps[2].text, "写解析器");
  assert.equal(planView(desk, true).mode, "running");
  const todo = planOf("s-plan-todo");
  assert.equal(`${todo.position}/${todo.total}`, "2/5");
  assert.equal(todo.steps[1].text, "正在改写核心逻辑");
  assert.equal(planOf("s-plan-done").allDone, true);
  assert.equal(planView(planOf("s-plan-done"), false).mode, "done");
  assert.equal(planView(planOf("s-plan-after"), false), null);
  assert.equal(planOf("s-plan-none"), null);
});

test("the first page of the far session only knows the progress, the whole conversation knows every step", () => {
  const firstPage = planOf("s-plan-far", 80);
  assert.equal(firstPage.steps, null);
  assert.equal(`${firstPage.position}/${firstPage.total}`, "4/6");
  assert.equal(planOf("s-plan-far").steps.length, 6);
});

test("the long session keeps 30 steps and shows the odd characters in a visible form", () => {
  const plan = planOf("s-plan-long");
  assert.equal(plan.total, 30);
  assert.match(plan.steps[0].text, /U\+200B/);
  assert.match(plan.steps[1].text, /U\+202E/);
  assert.ok(plan.steps[3].text.length <= 201);
  assert.equal(plan.steps[4].text, "有 换行 和制表符的一步");
  assert.equal(planView(plan, true).rows.length, 30);
});

test("the plan command appends a call and a result that keep the fold in step", async () => {
  const log = [];
  const messages = planTranscript("s-plan-desk", NOW);
  const append = (id, role, blocks) => {
    const message = { id: `n${messages.length}`, seq: messages.length + 1, role, blocks };
    messages.push(message);
    return message;
  };
  const state = {};
  const events = { appended: (id, message) => log.push(message) };
  assert.match(runPlan({ state, events, append, sessionId: "s-plan-desk", action: "advance" }), /第 4\/7 步/);
  await new Promise((resolve) => setTimeout(resolve, 800));
  assert.equal(log.length, 2);
  assert.deepEqual(derivePlan(pairTools(messages)).current, [4]);
  assert.equal(derivePlan(pairTools(messages)).uncertain, false);
  for (let index = 0; index < 4; index += 1) runPlan({ state, events, append, sessionId: "s-plan-desk", action: "done" });
  await new Promise((resolve) => setTimeout(resolve, 800));
  const finished = derivePlan(pairTools(messages));
  assert.equal(finished.allDone, true);
  assert.match(runPlan({ state, events, append, sessionId: "s-plan-none" }), /不能推进/);
  assert.match(en.planStep, /Step/);
});
