import assert from "node:assert/strict";
import test from "node:test";
import {
  advanceBreaks,
  AWAY_AFTER_SECONDS,
  DEFAULT_BREAK_REMINDERS,
  MAX_ITEMS,
  MAX_MINUTES,
  MAX_STEP_MS,
  nextBreakIcon,
  normalizeBreakReminders,
  snoozedProgress,
  SNOOZE_MS,
} from "../../../src/desktop/ui/features/timer/breakReminders.ts";
import { createReminderHandlers, queuedReminder } from "../../../src/desktop/ui/features/timer/reminderQueue.ts";

const here = { idleSeconds: 3, locked: false };
const on = { ...DEFAULT_BREAK_REMINDERS, enabled: true };
const minute = 60_000;

function run(settings, minutes, presence = here) {
  let progress = {};
  let due = [];
  for (let i = 0; i < minutes; i += 1) ({ progress, due } = advanceBreaks(settings, progress, minute, presence));
  return { progress, due };
}

test("defaults are off with a 60-minute sit and a 20-minute eye reminder", () => {
  assert.equal(DEFAULT_BREAK_REMINDERS.enabled, false);
  assert.deepEqual(DEFAULT_BREAK_REMINDERS.items.map(({ id, icon, minutes }) => [id, icon, minutes]), [["sit", "stand", 60], ["eyes", "eye", 20]]);
  assert.deepEqual(normalizeBreakReminders(undefined), DEFAULT_BREAK_REMINDERS);
  assert.deepEqual(normalizeBreakReminders("broken"), DEFAULT_BREAK_REMINDERS);
});

test("stored settings are cleaned up", () => {
  const items = Array.from({ length: MAX_ITEMS + 2 }, (_, index) => ({ id: `a${index}`, minutes: 10 }));
  const settings = normalizeBreakReminders({
    enabled: true,
    items: [{ id: "x", name: "y".repeat(80), icon: "rocket", minutes: 9999, enabled: false }, { id: "x" }, null, { name: "no id" }, ...items],
  });
  assert.equal(settings.enabled, true);
  assert.equal(settings.items.length, MAX_ITEMS);
  assert.deepEqual(settings.items[0], { id: "x", name: "y".repeat(40), icon: "bell", minutes: MAX_MINUTES, enabled: false });
  assert.deepEqual(normalizeBreakReminders({ enabled: true, items: [] }).items, []);
  assert.equal(normalizeBreakReminders({ enabled: "yes" }).enabled, false);
});

test("nothing counts while turned off", () => {
  assert.deepEqual(run(DEFAULT_BREAK_REMINDERS, 120), { progress: {}, due: [] });
});

test("each reminder comes due after its own interval", () => {
  assert.deepEqual(run(on, 19).due, []);
  assert.deepEqual(run(on, 20).due.map((item) => item.id), ["eyes"]);
  assert.deepEqual(run(on, 60).due.map((item) => item.id), ["sit", "eyes"]);
});

test("a due reminder stays due without counting past its interval", () => {
  const { progress } = run(on, 90);
  assert.equal(progress.eyes, 20 * minute);
  assert.equal(progress.sit, 60 * minute);
});

test("time does not count while locked or away", () => {
  assert.deepEqual(run(on, 30, { idleSeconds: 0, locked: true }).progress, { sit: 0, eyes: 0 });
  assert.deepEqual(run(on, 30, { idleSeconds: AWAY_AFTER_SECONDS, locked: false }).progress, { sit: 0, eyes: 0 });
  assert.equal(run(on, 30, { idleSeconds: AWAY_AFTER_SECONDS - 1, locked: false }).progress.sit, 30 * minute);
  assert.equal(run(on, 30, { idleSeconds: null, locked: false }).progress.sit, 30 * minute);
});

test("a long gap such as sleep counts at most one step", () => {
  const { progress } = advanceBreaks(on, {}, 3 * 60 * minute, here);
  assert.equal(progress.sit, MAX_STEP_MS);
  assert.equal(advanceBreaks(on, { sit: 5 }, -1000, here).progress.sit, 5);
});

test("disabled and removed reminders drop their progress", () => {
  const settings = { enabled: true, items: [{ ...on.items[0], enabled: false }] };
  assert.deepEqual(advanceBreaks(settings, { sit: 10, eyes: 10, gone: 10 }, minute, here).progress, {});
});

test("snoozing brings the reminder back after five more minutes", () => {
  const eyes = on.items[1];
  let progress = { ...run(on, 20).progress, eyes: snoozedProgress(eyes) };
  assert.equal(progress.eyes, 20 * minute - SNOOZE_MS);
  let due = [];
  for (let i = 0; i < 4; i += 1) ({ progress, due } = advanceBreaks(on, progress, minute, here));
  assert.deepEqual(due, []);
  ({ due } = advanceBreaks(on, progress, minute, here));
  assert.deepEqual(due.map((item) => item.id), ["eyes"]);
  assert.equal(snoozedProgress({ ...eyes, minutes: 2 }), 0);
});

test("icons cycle through the whole set", () => {
  assert.equal(nextBreakIcon("stand"), "eye");
  assert.equal(nextBreakIcon("bell"), "stand");
});

test("the kernel learns what a reminder offers, never the functions behind it", () => {
  const offered = queuedReminder({ id: "a", source: "break", icon: "eye", title: "A", onSnooze: () => undefined, onDismiss: () => undefined });
  assert.deepEqual(offered, { id: "a", source: "break", icon: "eye", title: "A", completable: false, ownerSnoozes: true });
  assert.equal(queuedReminder({ id: "b", source: "todos", icon: "flag", title: "B", onComplete: () => undefined }).completable, true);
});

test("an action runs its owner once, and a kept snooze can still be completed later", () => {
  const ran = [];
  const handlers = createReminderHandlers();
  handlers.keep({ id: "a", source: "todos", icon: "bell", title: "A", onComplete: () => ran.push("complete") });
  handlers.run("a", "snooze");
  assert.equal(handlers.completes("a"), true);
  handlers.run("a", "complete");
  handlers.run("a", "complete");
  assert.deepEqual(ran, ["complete"]);
  assert.equal(handlers.completes("a"), false);
});

test("replacing a source forgets only its own dropped reminders", () => {
  const ran = [];
  const handlers = createReminderHandlers();
  const entry = (id, source) => ({ id, source, icon: "bell", title: id, onDismiss: () => ran.push(id) });
  for (const reminder of [entry("a", "break"), entry("b", "break"), entry("c", "todos")]) handlers.keep(reminder);
  handlers.dropSource("break", [entry("b", "break")]);
  for (const id of ["a", "b", "c"]) handlers.run(id, "dismiss");
  assert.deepEqual(ran, ["b", "c"]);
});
