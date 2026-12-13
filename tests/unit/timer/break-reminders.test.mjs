import assert from "node:assert/strict";
import test from "node:test";
import {
  DEFAULT_BREAK_REMINDERS,
  MAX_ITEMS,
  MAX_MINUTES,
  nextBreakIcon,
  normalizeBreakReminders,
} from "../../../src/desktop/ui/features/timer/breakReminders.ts";
import { createReminderHandlers, queuedReminder } from "../../../src/desktop/ui/features/timer/reminderQueue.ts";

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
