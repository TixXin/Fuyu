import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { openOwnFile, storedObject, type LoadedFile } from "../../../../../packages/own-data-file/src/index.mjs";
import { currentLocale } from "./locale.ts";
import { normalizeStored, type StoredPomodoro } from "./model.ts";

export function mergeBack(before: StoredPomodoro, now: StoredPomodoro, loaded: StoredPomodoro): StoredPomodoro {
  const grown = (key: "rounds" | "streak") => (now.date !== loaded.date ? 0 : now[key] - (before.date === now.date ? before[key] : 0));
  const started = now.activeTimerId !== null && now.activeTimerId !== before.activeTimerId;
  const run = started ? now : loaded;
  const rounds = Math.max(0, grown("rounds"));
  const tookLongBreak = grown("streak") < grown("rounds");
  return {
    ...loaded,
    rounds: loaded.rounds + rounds,
    streak: tookLongBreak ? now.streak : loaded.streak + Math.max(0, grown("streak")),
    phase: run.phase,
    activeTimerId: run.activeTimerId,
    activeTodoId: run.activeTodoId,
    activeLabel: run.activeLabel,
    plannedMs: run.plannedMs,
    awayPaused: run.awayPaused,
    timersHidden: run.timersHidden,
    breakDue: started || rounds > 0 || tookLongBreak ? now.breakDue : loaded.breakDue,
    lastTodoId: now.lastTodoId ?? loaded.lastTodoId,
  };
}

export function openPomodoro(ctx: Context, current: () => StoredPomodoro, back: (merged: StoredPomodoro) => void) {
  const storedOf = ({ value }: LoadedFile<StoredPomodoro>) => value ?? normalizeStored(null);
  const file = openOwnFile<StoredPomodoro>(join(ctx.dataDir, "pomodoro.json"), {
    parse: (raw) => normalizeStored(storedObject(raw)),
    locale: currentLocale,
    every: (run, ms) => ctx.setInterval(run, ms),
    back: (loaded) => {
      const merged = mergeBack(before, current(), storedOf(loaded));
      saveQuietly(merged);
      back(merged);
    },
  });
  const stored = storedOf(file.load());
  const before = { ...stored };

  function saveQuietly(next: StoredPomodoro) {
    try {
      file.save(next);
    } catch {
      return;
    }
  }

  return { stored, saveQuietly, save: file.save, waiting: file.waiting, edit: file.editing(ctx.clients) };
}
