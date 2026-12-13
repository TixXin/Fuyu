import assert from "node:assert/strict";
import { test } from "node:test";
import { EMPTY_DAILY } from "../../../src/desktop/ui/features/daily-widgets/dailyFormat.ts";
import { dayKey } from "../../../src/desktop/ui/features/daily-widgets/days.ts";
import { withFinishedRound } from "../../../src/desktop/ui/features/daily-widgets/pomodoroRound.ts";

const endsAt = new Date(2026, 11, 12, 23, 50).getTime();
const day = dayKey(new Date(endsAt));
const running = { ...EMPTY_DAILY, focus: { [day]: 15 }, pomodoro: { endsAt, leftMs: 10_000, minutes: 45 } };

test("a finished round counts on the day it ended, however late a page records it", () => {
  const next = withFinishedRound(running, { endsAt, minutes: 45 });
  assert.equal(day, "2026-12-12");
  assert.deepEqual(next.focus, { [day]: 60 });
  assert.deepEqual(next.checkins, [day]);
  assert.deepEqual(next.pomodoro, { endsAt: null, leftMs: 45 * 60_000, minutes: 45 });
});

test("recording the same round again, or one the user has replaced, changes nothing", () => {
  const once = withFinishedRound(running, { endsAt, minutes: 45 });
  assert.equal(withFinishedRound(once, { endsAt, minutes: 45 }), once);
  const restarted = { ...running, pomodoro: { ...running.pomodoro, endsAt: endsAt + 1 } };
  assert.equal(withFinishedRound(restarted, { endsAt, minutes: 45 }), restarted);
});
