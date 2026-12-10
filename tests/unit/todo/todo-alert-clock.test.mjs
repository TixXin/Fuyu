import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { runInNewContext } from "node:vm";
import ts from "typescript";
import * as leadingTimeModule from "../../../src/desktop/ui/features/todos/leadingTime.ts";
import * as stagedRemindersModule from "../../../src/desktop/ui/features/todos/stagedReminders.ts";
import { resolveTodoAlertState } from "../../../src/desktop/ui/features/todos/stagedReminders.ts";
import * as todoAlertStateModule from "../../../src/desktop/ui/features/todos/todoAlertState.ts";
import * as todoPrefsModule from "../../../src/desktop/ui/features/todos/todoPrefs.ts";
import { normalizeTodoPrefs } from "../../../src/desktop/ui/features/todos/todoPrefs.ts";
import { scheduledTodoTimeMs } from "../../../src/desktop/ui/features/todos/useTodoTimedReminders.ts";

function mountAlertClock(initialNow, initialArgs) {
  let now = initialNow;
  let args = initialArgs;
  let seq = 0;
  let cursor = 0;
  let dirty = false;
  let value;
  const slots = [];
  const timers = new Map();
  let pending = [];
  class FakeDate extends Date {
    constructor(...values) {
      if (values.length === 0) super(now);
      else super(...values);
    }
    static now() {
      return now;
    }
  }
  const react = {
    useState(init) {
      const idx = cursor++;
      if (!(idx in slots)) slots[idx] = typeof init === "function" ? init() : init;
      return [
        slots[idx],
        (next) => {
          const updated = typeof next === "function" ? next(slots[idx]) : next;
          if (!Object.is(updated, slots[idx])) {
            slots[idx] = updated;
            dirty = true;
          }
        },
      ];
    },
    useRef(init) {
      const idx = cursor++;
      if (!(idx in slots)) slots[idx] = { current: init };
      return slots[idx];
    },
    useMemo(factory, deps) {
      const idx = cursor++;
      const prev = slots[idx];
      if (!prev || deps.some((d, i) => !Object.is(d, prev.deps[i]))) {
        slots[idx] = { deps, val: factory() };
      }
      return slots[idx].val;
    },
    useEffect(effect, deps) {
      const idx = cursor++;
      const prev = slots[idx];
      if (!prev || deps.some((d, i) => !Object.is(d, prev.deps[i]))) {
        pending.push(() => {
          prev?.cleanup?.();
          slots[idx] = { deps, cleanup: effect() };
        });
      }
    },
  };
  const modules = {
    react,
    "./leadingTime.ts": leadingTimeModule,
    "./stagedReminders.ts": stagedRemindersModule,
    "./todoAlertState.ts": todoAlertStateModule,
    "./todoPrefs.ts": todoPrefsModule,
  };
  const code = ts.transpileModule(
    readFileSync(new URL("../../../src/desktop/ui/features/todos/useTodoAlertClock.ts", import.meta.url), "utf8"),
    { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } },
  ).outputText;
  const exports = {};
  const winListeners = new Map();
  const docListeners = new Map();
  const add = (map, type, fn) => {
    const list = map.get(type) ?? new Set();
    list.add(fn);
    map.set(type, list);
  };
  const remove = (map, type, fn) => {
    map.get(type)?.delete(fn);
  };
  const emit = (map, type) => {
    for (const fn of [...(map.get(type) ?? [])]) {
      fn();
      if (dirty) render();
    }
  };
  const win = {
    setTimeout(cb, delay) {
      const id = ++seq;
      timers.set(id, { at: now + delay, cb });
      return id;
    },
    clearTimeout(id) {
      timers.delete(id);
    },
    addEventListener(type, fn) {
      add(winListeners, type, fn);
    },
    removeEventListener(type, fn) {
      remove(winListeners, type, fn);
    },
  };
  const doc = {
    visibilityState: "visible",
    addEventListener(type, fn) {
      add(docListeners, type, fn);
    },
    removeEventListener(type, fn) {
      remove(docListeners, type, fn);
    },
  };
  runInNewContext(code, { exports, require: (id) => modules[id], Date: FakeDate, window: win, document: doc });
  const render = (nextArgs = args) => {
    args = nextArgs;
    do {
      dirty = false;
      cursor = 0;
      pending = [];
      value = exports.useTodoAlertNow(...args);
      pending.forEach((fn) => fn());
    } while (dirty);
    return value;
  };
  const advanceTo = (targetMs) => {
    while (true) {
      const due = [...timers.entries()]
        .filter(([, t]) => t.at <= targetMs)
        .sort((a, b) => a[1].at - b[1].at)[0];
      if (!due) break;
      timers.delete(due[0]);
      now = due[1].at;
      due[1].cb();
      if (dirty) render();
    }
    now = targetMs;
  };
  const sleep = (durationMs) => {
    for (const timer of timers.values()) timer.at += durationMs;
    now += durationMs;
  };
  const dispatchFocus = () => emit(winListeners, "focus");
  const dispatchVisibility = (state) => {
    doc.visibilityState = state;
    emit(docListeners, "visibilitychange");
  };
  render();
  return {
    render,
    advanceTo,
    sleep,
    dispatchFocus,
    dispatchVisibility,
    get timerCount() {
      return timers.size;
    },
    get value() {
      return value;
    },
  };
}

test("useTodoAlertNow wakes at logical day boundary without timed todos and tracks next-day timed alerts", () => {
  const prefs = normalizeTodoPrefs({ dayStartHour: 4, timedApproachingMinutes: 15, timedOverdueMinutes: 15 });
  const day1 = "2026-12-06";
  const day2 = "2026-12-07";
  const clock = mountAlertClock(scheduledTodoTimeMs(day1, 23, 30), [[], day1, prefs, "boundary"]);
  assert.equal(clock.value.includeTimed, true);
  assert.equal(clock.timerCount, 1);

  clock.advanceTo(scheduledTodoTimeMs(day2, 2, 0));
  assert.equal(clock.value.includeTimed, true);

  clock.advanceTo(scheduledTodoTimeMs(day2, 4, 1));
  const standup = { id: "m1", title: "09:00 晨会", completed: false };
  clock.render([[standup], day2, prefs, "boundary"]);
  assert.equal(clock.value.includeTimed, true);
  assert.equal(
    resolveTodoAlertState(standup, { today: day2, nowMs: clock.value.nowMs, prefs, includeTimed: clock.value.includeTimed }),
    null,
  );

  clock.advanceTo(scheduledTodoTimeMs(day2, 8, 46));
  assert.equal(
    resolveTodoAlertState(standup, { today: day2, nowMs: clock.value.nowMs, prefs, includeTimed: clock.value.includeTimed })?.stage,
    "approaching",
  );

  clock.advanceTo(scheduledTodoTimeMs(day2, 9, 1));
  assert.equal(
    resolveTodoAlertState(standup, { today: day2, nowMs: clock.value.nowMs, prefs, includeTimed: clock.value.includeTimed })?.stage,
    "due",
  );

  clock.advanceTo(scheduledTodoTimeMs(day2, 9, 16));
  assert.equal(
    resolveTodoAlertState(standup, { today: day2, nowMs: clock.value.nowMs, prefs, includeTimed: clock.value.includeTimed })?.stage,
    "overdue",
  );
});

test("useTodoAlertNow refreshes immediately when a timed todo is added inside an active stage window", () => {
  const date = "2026-12-06";
  const prefs = normalizeTodoPrefs({ timedApproachingMinutes: 15, timedOverdueMinutes: 15 });
  const clock = mountAlertClock(scheduledTodoTimeMs(date, 9, 0), [[], date, prefs, "boundary"]);
  const call = { id: "c1", title: "15:00 回电话", completed: false };

  clock.advanceTo(scheduledTodoTimeMs(date, 14, 50));
  clock.render([[call], date, prefs, "boundary"]);
  assert.equal(
    resolveTodoAlertState(call, { today: date, nowMs: clock.value.nowMs, prefs, includeTimed: clock.value.includeTimed })?.stage,
    "approaching",
  );

  clock.advanceTo(scheduledTodoTimeMs(date, 15, 1));
  assert.equal(
    resolveTodoAlertState(call, { today: date, nowMs: clock.value.nowMs, prefs, includeTimed: clock.value.includeTimed })?.stage,
    "due",
  );
});

test("useTodoAlertNow catches up within a minute after the computer sleeps past a stage boundary", () => {
  const date = "2026-12-06";
  const prefs = normalizeTodoPrefs({ timedApproachingMinutes: 15, timedOverdueMinutes: 15 });
  const call = { id: "c1", title: "15:00 回电话", completed: false };
  const clock = mountAlertClock(scheduledTodoTimeMs(date, 9, 0), [[call], date, prefs, "boundary"]);
  const stage = () =>
    resolveTodoAlertState(call, { today: date, nowMs: clock.value.nowMs, prefs, includeTimed: clock.value.includeTimed })?.stage ?? null;

  clock.advanceTo(scheduledTodoTimeMs(date, 10, 0));
  assert.equal(stage(), null);
  clock.sleep(5 * 60 * 60_000);
  clock.advanceTo(scheduledTodoTimeMs(date, 15, 1));
  assert.equal(stage(), "due");
  assert.equal(clock.timerCount, 1);
});

test("useTodoAlertNow refreshes immediately on focus or visibilitychange after sleep without waiting 60 seconds", () => {
  const date = "2026-12-06";
  const prefs = normalizeTodoPrefs({ timedApproachingMinutes: 15, timedOverdueMinutes: 15 });
  const call = { id: "c1", title: "15:00 回电话", completed: false };
  const clock = mountAlertClock(scheduledTodoTimeMs(date, 9, 0), [[call], date, prefs, "boundary"]);
  const stage = () =>
    resolveTodoAlertState(call, { today: date, nowMs: clock.value.nowMs, prefs, includeTimed: clock.value.includeTimed })?.stage ?? null;

  clock.advanceTo(scheduledTodoTimeMs(date, 10, 0));
  assert.equal(stage(), null);

  clock.sleep(5 * 60 * 60_000 + 10_000);
  assert.equal(stage(), null);
  clock.dispatchFocus();
  assert.equal(stage(), "due");
  assert.equal(clock.timerCount, 1);

  clock.sleep(16 * 60_000);
  clock.dispatchVisibility("hidden");
  assert.equal(stage(), "due");
  clock.dispatchVisibility("visible");
  assert.equal(stage(), "overdue");
  assert.equal(clock.timerCount, 1);
});
