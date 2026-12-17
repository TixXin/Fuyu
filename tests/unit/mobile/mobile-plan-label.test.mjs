import assert from "node:assert/strict";
import test from "node:test";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import { deriveWorkingActivity } from "../../../src/mobile/src/ui/session/workingActivity.ts";
import { toolLabel, toolVerbKey } from "../../../src/mobile/src/ui/session/toolLabel.ts";

const ok = (output) => ({ kind: "toolResult", output, isError: false, truncated: false });
const DESK = "mcp__ccd_turn__update_plan";
const NAMES = [DESK, "TodoWrite", "todowrite", "todo_write", "write_todos", "update_plan", "update_steps", "TaskCreate", "TaskUpdate"];

test("every plan tool is labelled as a plan update, never by its raw name", () => {
  for (const name of NAMES) {
    const label = toolLabel(name, "{}");
    assert.equal(label.verb, "toolTodos", name);
    assert.equal(toolVerbKey(label.verb, true), "workingToolTodos", name);
  }
  assert.equal(zh.toolTodos, "更新了计划");
  assert.equal(en.toolTodos, "Updated plan");
  assert.doesNotMatch(zh.workingToolTodos, /待办/);
});

test("the card target is the progress after this call", () => {
  assert.equal(toolLabel(DESK, '{"advance":true}', ok("Plan updated: step 3 of 7 is in progress.")).target, "3/7");
  assert.equal(toolLabel(DESK, '{"advance":true}', ok("Plan updated: every step is done.")).target, null);
  const list = JSON.stringify({ todos: [{ content: "a", status: "completed" }, { content: "b", status: "in_progress" }, { content: "c", status: "pending" }] });
  assert.equal(toolLabel("TodoWrite", list, ok("ok")).target, "2/3");
  assert.equal(toolLabel("TodoWrite", list).target, "2/3");
  assert.equal(toolLabel("TodoWrite", '{"todos":[]}').target, null);
  assert.equal(toolLabel(DESK, '{"advance":true}').target, null);
});

test("the running row for a plan tool does not show the raw name", () => {
  const messages = [{ id: "m1", seq: 1, role: "assistant", blocks: [{ kind: "tool", name: DESK, input: '{"advance":true}' }] }];
  const activity = deriveWorkingActivity({ working: true, messages, hasStreamDraft: false, now: 1000 });
  assert.equal(activity.tool.verb, "toolTodos");
  assert.notEqual(toolVerbKey(activity.tool.verb, activity.toolRunning), null);
});
