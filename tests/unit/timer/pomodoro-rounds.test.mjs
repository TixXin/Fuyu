import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";
import ts from "typescript";
import { EMPTY_DAILY, POMODORO_LENGTHS } from "../../../src/desktop/ui/features/daily-widgets/dailyFormat.ts";
import { dayKey } from "../../../src/desktop/ui/features/daily-widgets/days.ts";
import { withFinishedRound } from "../../../src/desktop/ui/features/daily-widgets/pomodoroRound.ts";

const POMODORO_JS = ts.transpileModule(
  readFileSync(new URL("../../../src/desktop/ui/features/daily-widgets/pomodoro.ts", import.meta.url), "utf8"),
  { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } },
).outputText;

function loadPomodoro({ deferListen = false } = {}) {
  let daily = { ...EMPTY_DAILY, pomodoro: { ...EMPTY_DAILY.pomodoro } };
  let listenCalls = 0;
  let unlistenCalls = 0;
  let activeCallback = null;
  let resolveListen = null;
  let currentFinished = null;
  const api = {
    dismissPomodoroReminder: async () => undefined,
    forgetFinishedPomodoros: async () => undefined,
    getFinishedPomodoros: async () => [],
    reportPomodoro: async () => undefined,
    listenPomodoroFinished: (callback) => {
      listenCalls += 1;
      activeCallback = callback;
      const stop = () => {
        unlistenCalls += 1;
        if (activeCallback === callback) activeCallback = null;
      };
      if (!deferListen) return Promise.resolve(stop);
      return new Promise((resolve) => {
        resolveListen = () => resolve(stop);
      });
    },
  };
  const react = {
    useSyncExternalStore: (_subscribe, getSnapshot) => {
      currentFinished = getSnapshot();
      return currentFinished;
    },
  };
  const exports = {};
  runInNewContext(POMODORO_JS, {
    exports,
    console,
    Date,
    Promise,
    Set,
    Math,
    require: (specifier) => {
      if (specifier === "react") return react;
      if (specifier === "./api.ts") return api;
      if (specifier === "./dailyFormat.ts") return { POMODORO_LENGTHS };
      if (specifier === "./pomodoroRound.ts") return { withFinishedRound };
      if (specifier === "./store.ts") {
        return {
          currentDaily: () => daily,
          commitDaily: (next) => {
            daily = next;
          },
        };
      }
      throw new Error(`Unexpected import: ${specifier}`);
    },
  });
  return {
    exports,
    stats: () => ({ listenCalls, unlistenCalls, listening: activeCallback !== null }),
    emit: (round) => activeCallback?.(round),
    finished: () => {
      const value = exports.useFinishedPomodoro();
      return value ? { ...value } : null;
    },
    resolveListen: () => resolveListen?.(),
  };
}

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

test("unmounting the widget before the runner keeps pomodoro-finished listening until daily-widgets turns off", async () => {
  const mod = loadPomodoro();
  const stopWidget = mod.exports.connectPomodoro();
  const stopRunner = mod.exports.connectPomodoro();
  await Promise.resolve();
  assert.deepEqual(mod.stats(), { listenCalls: 1, unlistenCalls: 0, listening: true });

  mod.emit({ endsAt: 10_000, minutes: 25, announce: true });
  assert.deepEqual(mod.finished(), { minutes: 25, at: 10_000 });

  stopWidget();
  stopWidget();
  assert.deepEqual(mod.stats(), { listenCalls: 1, unlistenCalls: 0, listening: true });
  assert.deepEqual(mod.finished(), { minutes: 25, at: 10_000 });

  mod.emit({ endsAt: 20_000, minutes: 25, announce: true });
  assert.deepEqual(mod.finished(), { minutes: 25, at: 20_000 });

  stopRunner();
  assert.deepEqual(mod.stats(), { listenCalls: 1, unlistenCalls: 1, listening: false });
  assert.equal(mod.finished(), null);
});

test("unmounting the widget while listen is still pending keeps the listener once resolved until the runner unmounts", async () => {
  const mod = loadPomodoro({ deferListen: true });
  const stopWidget = mod.exports.connectPomodoro();
  const stopRunner = mod.exports.connectPomodoro();

  stopWidget();
  mod.resolveListen();
  await Promise.resolve();
  await Promise.resolve();
  assert.deepEqual(mod.stats(), { listenCalls: 1, unlistenCalls: 0, listening: true });

  stopRunner();
  assert.deepEqual(mod.stats(), { listenCalls: 1, unlistenCalls: 1, listening: false });
});
