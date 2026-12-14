import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { messagesV1, timersV1, todosV1, type Timer } from "@fuyu/plugin-services";
import { Heartbeat, WAKE_WAIT_MS, watchAway, type Beat } from "./away.ts";
import {
  METHODS, TOPICS, formatMs, isPaused, isTicking, msUntilNextDay, nextBreak, applySettings,
  phaseMinutes, remainingMs, settingsOf, todayKey,
  type AwayReason, type BreakKind, type OpenTodoItem, type Phase, type PomodoroSettings, type PomodoroSnapshot,
} from "./model.ts";
import { bindLocale } from "./locale.ts";
import { registerPomodoroService } from "./pomodoroService.ts";
import { createPomodoroSurface } from "./surface.ts";
import { readStored, writeStored, writeStoredStrict } from "./storage.ts";
import { COMMAND_TITLES, NOTICE_ACTIONS, text } from "./text.ts";

export const name = "@fuyu/pomodoro";
export const inject = ["clients", "commands", "timers/v1", "todos/v1", "messages/v1"];

export function apply(ctx: Context) {
  bindLocale(ctx);
  const timers = ctx.services.get(timersV1);
  const todos = ctx.services.get(todosV1);
  const messages = ctx.services.get(messagesV1);
  const stateFile = join(ctx.dataDir, "pomodoro.json");

  let stored = readStored(stateFile);
  let activeTimer: Timer | null = null;
  let openTodos: OpenTodoItem[] = [];
  let stopTick: (() => Promise<void>) | null = null;
  let completing = false;
  let starting = 0;
  let deferred: string | null = null;
  let backNoticed = false;
  let awayQueue: Promise<unknown> = Promise.resolve();
  const heart = new Heartbeat();
  const away = watchAway(ctx, heart, {
    away: (reason, from) => queueAway(() => pauseForAway(reason, from)),
    back: () => queueAway(comeBack),
    availability: () => publish(),
  });

  function rollDay() {
    const today = todayKey();
    if (stored.date === today) return;
    stored.date = today;
    stored.rounds = 0;
    stored.streak = 0;
    stored.breakDue = null;
  }

  function save() {
    rollDay();
    writeStored(stateFile, stored);
  }

  function snapshot(at = Date.now()): PomodoroSnapshot {
    rollDay();
    return {
      timer: activeTimer,
      at,
      phase: stored.activeTimerId ? stored.phase : null,
      activeTodoId: stored.activeTodoId,
      activeLabel: stored.activeLabel,
      rounds: stored.rounds,
      breakDue: stored.breakDue,
      openTodos,
      settings: settingsOf(stored),
      timersHidden: stored.timersHidden,
      plannedMs: stored.activeTimerId ? stored.plannedMs : null,
      awayPaused: stored.activeTimerId ? stored.awayPaused : null,
      awayWatch: away.available(),
    };
  }

  function syncTicker(at: number) {
    const ticking = isTicking(activeTimer, at);
    if (ticking && !stopTick) {
      stopTick = ctx.setInterval(() => {
        const now = Date.now();
        if (activeTimer) heart.beat(now, remainingMs(activeTimer, now));
        const dayChanged = stored.date !== todayKey();
        const next = snapshot(now);
        if (dayChanged) {
          writeStored(stateFile, stored);
          ctx.clients.publish(TOPICS.snapshot, next);
          pomodoroService.notifyChanged(next);
        }
        surface.sync(next);
      }, 1000);
    } else if (!ticking && stopTick) {
      void stopTick();
      stopTick = null;
    }
  }

  const pomodoroService = registerPomodoroService(ctx, () => snapshot());
  const surface = createPomodoroSurface(ctx);

  function publish(at = Date.now()): PomodoroSnapshot {
    syncTicker(at);
    away.setWatching(stored.pauseWhenAway && stored.phase === "focus" && stored.activeTimerId !== null);
    const next = snapshot(at);
    ctx.clients.publish(TOPICS.snapshot, next);
    pomodoroService.notifyChanged(next);
    surface.sync(next);
    return next;
  }

  function clearActive() {
    stored.phase = null;
    stored.activeTimerId = null;
    stored.activeTodoId = null;
    stored.activeLabel = "";
    stored.plannedMs = null;
    stored.awayPaused = null;
    activeTimer = null;
    heart.reset();
  }

  async function removeActive() {
    const previous = stored.activeTimerId;
    clearActive();
    if (previous) await timers.remove({ id: previous }).catch(() => {});
  }

  async function loadTodos() {
    const day = await todos.list({});
    openTodos = day.todos.filter((item) => !item.completed).map((item) => ({ id: item.id, title: item.title }));
  }

  async function refreshTodos() {
    try {
      await loadTodos();
      publish();
    } catch {}
  }

  async function findTodo(todoId: unknown): Promise<OpenTodoItem | null> {
    const wanted = typeof todoId === "string" ? todoId.trim() : "";
    if (!wanted) return null;
    let match = openTodos.find((item) => item.id === wanted);
    if (!match) {
      await loadTodos().catch(() => {});
      match = openTodos.find((item) => item.id === wanted);
    }
    return match ?? null;
  }

  async function startHidden(durationMs: number): Promise<Timer> {
    starting += 1;
    try {
      return (await timers.start({ kind: "countdown", durationMs, hidden: true })).timer;
    } finally {
      starting -= 1;
    }
  }

  async function startPhase(phase: Phase, todoId: unknown = null): Promise<PomodoroSnapshot> {
    await removeActive();
    rollDay();
    const todo = phase === "focus" ? await findTodo(todoId) : null;
    const durationMs = phaseMinutes(phase, stored) * 60_000;
    const timer = await startHidden(durationMs);
    stored.timersHidden = timer.hidden === true;
    stored.phase = phase;
    stored.activeTimerId = timer.id;
    stored.activeTodoId = todo?.id ?? null;
    stored.activeLabel = todo?.title ?? "";
    stored.breakDue = null;
    stored.plannedMs = durationMs;
    stored.awayPaused = null;
    heart.reset();
    if (phase === "focus") stored.lastTodoId = todo?.id ?? null;
    if (phase === "long") stored.streak = 0;
    activeTimer = timer;
    save();
    return publish();
  }

  function startBreak(): Promise<PomodoroSnapshot> {
    return startPhase(stored.breakDue ?? nextBreak(stored.streak, stored));
  }

  async function setPaused(paused: boolean): Promise<PomodoroSnapshot> {
    const id = stored.activeTimerId;
    const at = Date.now();
    if (id && (paused ? isTicking(activeTimer, at) : isPaused(activeTimer, at))) {
      const result = await (paused ? timers.pause({ id }) : timers.resume({ id }));
      activeTimer = result.timer;
    }
    if (!paused) {
      heart.reset();
      if (stored.awayPaused) {
        stored.awayPaused = null;
        save();
      }
    }
    return publish();
  }

  function queueAway(step: () => Promise<void> | void) {
    awayQueue = awayQueue.then(step).catch(() => {});
  }

  async function pauseForAway(reason: AwayReason, from: Beat | null) {
    const id = stored.activeTimerId;
    const timer = activeTimer;
    if (!stored.pauseWhenAway || stored.phase !== "focus" || !id || !timer) return;
    const ticking = isTicking(timer, Date.now());
    if (from && (timer.runningSince !== null || timer.alerted)) {
      const next = await startHidden(Math.max(1000, from.left));
      stored.activeTimerId = next.id;
      activeTimer = next;
      await timers.remove({ id }).catch(() => {});
      activeTimer = (await timers.pause({ id: next.id })).timer;
    } else if (ticking) activeTimer = (await timers.pause({ id })).timer;
    else return;
    heart.reset();
    stored.awayPaused = reason;
    backNoticed = false;
    save();
    publish();
  }

  async function comeBack() {
    const reason = stored.awayPaused;
    const at = Date.now();
    if (!reason || backNoticed || !activeTimer || !isPaused(activeTimer, at)) return;
    backNoticed = true;
    await notify(text.notice.awayTitle(reason), text.notice.awayBody(stored.activeLabel, formatMs(remainingMs(activeTimer, at))), [text.notice.resume]);
  }

  async function stop(): Promise<PomodoroSnapshot> {
    await removeActive();
    save();
    return publish();
  }

  function notify(title: string, body: string, actions: string[]) {
    return messages.notify({ source: name, pluginId: name, title, body, durationMs: 10_000, actions }).catch(() => {});
  }

  function countText() {
    const goal = stored.dailyGoal;
    const count = text.notice.count(stored.rounds, goal);
    return goal > 0 && stored.rounds === goal ? `${count} · ${text.notice.goalReached}` : count;
  }

  async function recordFocus(todoId: string, focusedMs: number) {
    const minutes = Math.round(focusedMs / 60_000);
    if (minutes < 1) return;
    await todos.update({ id: todoId, addFocusMinutes: minutes }).catch(() => {});
  }

  async function finishFocus(label: string) {
    stored.rounds += 1;
    stored.streak += 1;
    const kind: BreakKind = nextBreak(stored.streak, stored);
    const count = countText();
    const body = label ? `${label} · ${count}` : count;
    if (stored.autoStartBreak) {
      await startPhase(kind);
      await notify(text.notice.focusDone, `${body} · ${text.notice.breakStarted(kind, phaseMinutes(kind, stored))}`, [text.notice.again]);
      return;
    }
    stored.breakDue = kind;
    save();
    publish();
    await notify(text.notice.focusDone, body, [text.notice.takeBreak, text.notice.again]);
  }

  async function finishBreak() {
    if (stored.autoStartFocus) {
      await startPhase("focus", stored.lastTodoId);
      await notify(text.notice.breakDone, text.notice.focusStarted(stored.rounds + 1), []);
      return;
    }
    save();
    publish();
    await notify(text.notice.breakDone, countText(), [text.notice.again]);
  }

  async function completePhase(timerId: string, waited = false) {
    if (completing || stored.activeTimerId !== timerId) return;
    if (!waited && stored.phase === "focus" && stored.pauseWhenAway && away.available() !== false && heart.sleptFrom(Date.now())) {
      if (deferred === timerId) return;
      deferred = timerId;
      ctx.setTimeout(() => {
        deferred = null;
        void completePhase(timerId, true);
      }, WAKE_WAIT_MS);
      return;
    }
    completing = true;
    try {
      rollDay();
      const phase = stored.phase ?? "focus";
      const label = stored.activeLabel;
      const todoId = stored.activeTodoId;
      const focusedMs = stored.plannedMs ?? (activeTimer?.id === timerId ? activeTimer.durationMs : phaseMinutes("focus", stored) * 60_000);
      clearActive();
      await timers.remove({ id: timerId }).catch(() => {});
      if (stored.sound) ctx.clients.publish(TOPICS.chime, { at: Date.now() });
      surface.celebrate(phase);
      if (phase === "focus" && todoId) await recordFocus(todoId, focusedMs);
      if (phase === "focus") await finishFocus(label);
      else await finishBreak();
    } finally {
      completing = false;
    }
  }

  function sweepOrphans(list: Timer[]) {
    if (starting > 0) return;
    for (const timer of list) {
      if (timer.hidden === true && timer.owner === name && timer.id !== stored.activeTimerId) {
        void timers.remove({ id: timer.id }).catch(() => {});
      }
    }
  }

  function handleTimers(list: { timers: Timer[]; at: number }) {
    sweepOrphans(list.timers);
    if (!stored.activeTimerId) {
      activeTimer = null;
      publish(list.at);
      return;
    }
    const found = list.timers.find((item) => item.id === stored.activeTimerId) ?? null;
    if (!found) {
      clearActive();
      save();
      publish(list.at);
      return;
    }
    activeTimer = found;
    if (found.alerted || remainingMs(found, list.at) <= 0) {
      void completePhase(found.id);
      return;
    }
    publish(list.at);
  }

  function scheduleDayRoll() {
    const stop = ctx.setTimeout(() => {
      if (stored.date !== todayKey()) {
        save();
        void refreshTodos();
      }
      scheduleDayRoll();
    }, Math.max(1_000, Math.min(60_000, msUntilNextDay())));
    (stop as { unref?: () => void }).unref?.();
  }

  timers.on("changed", handleTimers);
  timers.on("due", ({ timer }) => {
    if (timer.id === stored.activeTimerId) void completePhase(timer.id);
  });
  todos.on("changed", () => {
    void refreshTodos();
  });
  messages.on("action", ({ pluginId, action }) => {
    if (pluginId !== name) return;
    if (NOTICE_ACTIONS.again.includes(action)) void startPhase("focus", stored.lastTodoId).catch(() => {});
    else if (NOTICE_ACTIONS.takeBreak.includes(action)) void startBreak().catch(() => {});
    else if (NOTICE_ACTIONS.resume.includes(action)) void setPaused(false).catch(() => {});
  });

  void timers.list().then(handleTimers, () => {});
  void refreshTodos();
  scheduleDayRoll();

  const startCommand = (args?: { todoId?: unknown }) => {
    const at = Date.now();
    if (isPaused(activeTimer, at)) return setPaused(false);
    if (stored.phase === "focus" && isTicking(activeTimer, at)) return snapshot(at);
    return startPhase("focus", args?.todoId ?? null);
  };
  const togglePause = () => setPaused(isTicking(activeTimer, Date.now()));

  ctx.commands.register("start", startCommand, { title: COMMAND_TITLES.start, keybinding: "Ctrl+Alt+P" });
  ctx.commands.register("stop", stop, { title: COMMAND_TITLES.stop });
  ctx.commands.register("pause", togglePause, { title: COMMAND_TITLES.pause });

  ctx.clients.handle(METHODS.snapshot, () => snapshot());
  ctx.clients.handle(METHODS.start, (params?: { todoId?: unknown }) => startPhase("focus", params?.todoId ?? null));
  ctx.clients.handle(METHODS.startBreak, () => startBreak());
  ctx.clients.handle(METHODS.pause, () => setPaused(true));
  ctx.clients.handle(METHODS.resume, () => setPaused(false));
  ctx.clients.handle(METHODS.stop, () => stop());
  ctx.clients.handle(METHODS.setSettings, (params?: Partial<PomodoroSettings>) => {
    rollDay();
    const next = applySettings(stored, params);
    writeStoredStrict(stateFile, next);
    stored = next;
    return publish();
  });
}
