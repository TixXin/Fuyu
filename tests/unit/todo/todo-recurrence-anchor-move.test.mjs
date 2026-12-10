import assert from "node:assert/strict";
import test from "node:test";
import { anchorShiftedDate, rescheduleTaggedTodo, retagScheduledTodo } from "../../../src/desktop/ui/features/todos/anchorMove.ts";
import { alignToRecurrenceAnchor } from "../../../src/desktop/ui/features/todos/recurrence.ts";

const MONDAY = "2026-12-07";
const todo = (overrides) => ({ id: "t1", title: "写周报", completed: false, createdAt: 1, ...overrides });
const scheduled = (overrides) => ({ id: "s1", title: "写周报", date: "2026-12-11", createdAt: 1, ...overrides });

test("aligning to an anchor keeps a matching day and otherwise picks the nearest matching day after it", () => {
  assert.equal(alignToRecurrenceAnchor(MONDAY, { kind: "weekly", weekdays: [1, 5] }), MONDAY);
  assert.equal(alignToRecurrenceAnchor(MONDAY, { kind: "weekly", weekdays: [5] }), "2026-12-11");
  assert.equal(alignToRecurrenceAnchor("2026-12-11", { kind: "weekly", weekdays: [3] }), "2026-12-16");
  assert.equal(alignToRecurrenceAnchor("2026-12-13", { kind: "weekly", weekdays: [1] }), "2026-12-14");
  assert.equal(alignToRecurrenceAnchor("2026-12-11", { kind: "weekly", interval: 2, weekdays: [3] }), "2026-12-16");
  assert.equal(alignToRecurrenceAnchor(MONDAY, { kind: "monthly", monthDay: 7 }), MONDAY);
  assert.equal(alignToRecurrenceAnchor(MONDAY, { kind: "monthly", monthDay: 5 }), "2027-01-05");
  assert.equal(alignToRecurrenceAnchor("2027-02-01", { kind: "monthly", monthDay: 31 }), "2027-02-28");
  assert.equal(alignToRecurrenceAnchor(MONDAY, { kind: "yearly", month: 11, monthDay: 19 }), "2027-11-19");
  assert.equal(alignToRecurrenceAnchor(MONDAY, { kind: "yearly", month: 12, monthDay: 25 }), "2026-12-25");
  assert.equal(alignToRecurrenceAnchor(MONDAY, { kind: "lunarYearly", month: 1, monthDay: 1 }), "2027-02-06");
});

test("aligning leaves the date alone when the repeat has no anchor", () => {
  for (const recurrence of [undefined, { kind: "weekly" }, { kind: "monthly" }, { kind: "yearly" }, { kind: "daily" }, { kind: "workdays" }]) {
    assert.equal(alignToRecurrenceAnchor(MONDAY, recurrence), MONDAY);
  }
});

test("a date only shifts when the anchor itself changes", () => {
  assert.equal(anchorShiftedDate(undefined, { kind: "weekly", weekdays: [5] }, MONDAY), "2026-12-11");
  assert.equal(anchorShiftedDate({ kind: "weekly" }, { kind: "weekly", weekdays: [5] }, MONDAY), "2026-12-11");
  assert.equal(anchorShiftedDate({ kind: "weekly", weekdays: [5] }, { kind: "weekly", weekdays: [5], remaining: 3 }, MONDAY), null);
  assert.equal(anchorShiftedDate({ kind: "weekly", weekdays: [5] }, { kind: "weekly", weekdays: [1, 5] }, MONDAY), null);
  assert.equal(anchorShiftedDate({ kind: "weekly", weekdays: [5] }, undefined, MONDAY), null);
  assert.equal(anchorShiftedDate(undefined, { kind: "weekly" }, MONDAY), null);
});

test("setting a Friday anchor on a Monday todo moves it to this Friday with everything it carries", () => {
  const subtasks = [{ id: "st1", title: "收集数据", completed: false }];
  const moved = rescheduleTaggedTodo(
    todo({
      project: "工作",
      priority: "high",
      color: "blue",
      note: "附上数据",
      deadline: "2026-12-20",
      carriedFrom: "2026-12-06",
      subtasks,
      seriesId: "series-weekly-1",
      timeOfDay: "18:00",
    }),
    { recurrence: { kind: "weekly", weekdays: [5] }, time: "18:00" },
    MONDAY,
  );
  assert.deepEqual(moved, {
    id: "t1",
    title: "18:00 写周报",
    date: "2026-12-11",
    createdAt: 1,
    project: "工作",
    subtasks,
    note: "附上数据",
    seriesId: "series-weekly-1",
    timeOfDay: "18:00",
    priority: "high",
    color: "blue",
    recurrence: { kind: "weekly", weekdays: [5] },
    deadline: "2026-12-20",
  });
});

test("a todo stays on today's list when today matches, the anchor is unchanged or the tags do not touch the repeat", () => {
  assert.equal(rescheduleTaggedTodo(todo(), { recurrence: { kind: "weekly", weekdays: [1, 5] } }, MONDAY), null);
  assert.equal(rescheduleTaggedTodo(todo({ recurrence: { kind: "weekly", weekdays: [5] } }), { recurrence: { kind: "weekly", weekdays: [5] }, time: "09:00" }, MONDAY), null);
  assert.equal(rescheduleTaggedTodo(todo({ recurrence: { kind: "weekly", weekdays: [5] } }), { priority: "high" }, MONDAY), null);
  assert.equal(rescheduleTaggedTodo(todo({ recurrence: { kind: "weekly", weekdays: [5] } }), { recurrence: undefined }, MONDAY), null);
});

test("a todo with today's progress on it is not moved off today's list", () => {
  const friday = { recurrence: { kind: "weekly", weekdays: [5] } };
  assert.equal(rescheduleTaggedTodo(todo({ completed: true }), friday, MONDAY), null);
  assert.equal(rescheduleTaggedTodo(todo({ startedAt: 1_000 }), friday, MONDAY), null);
  assert.equal(rescheduleTaggedTodo(todo({ subtasks: [{ id: "a", title: "收集数据", completed: true }] }), friday, MONDAY), null);
  assert.equal(rescheduleTaggedTodo(todo({ focusMinutes: 25 }), friday, MONDAY), null);
});

test("changing a scheduled Friday todo to every Wednesday moves it to the next Wednesday", () => {
  const retagged = retagScheduledTodo(scheduled({ recurrence: { kind: "weekly", weekdays: [5] } }), { recurrence: { kind: "weekly", weekdays: [3] } });
  assert.equal(retagged.date, "2026-12-16");
  assert.deepEqual(retagged.recurrence, { kind: "weekly", weekdays: [3] });
});

test("a scheduled todo keeps its date when its anchor matches or only other tags change", () => {
  assert.equal(retagScheduledTodo(scheduled(), { recurrence: { kind: "weekly", weekdays: [5] } }).date, "2026-12-11");
  assert.equal(retagScheduledTodo(scheduled({ recurrence: { kind: "weekly", weekdays: [3] } }), { color: "red" }).date, "2026-12-11");
  assert.equal(retagScheduledTodo(scheduled({ recurrence: { kind: "weekly", weekdays: [3] } }), { recurrence: { kind: "weekly", weekdays: [3] }, time: "08:00" }).date, "2026-12-11");
});
