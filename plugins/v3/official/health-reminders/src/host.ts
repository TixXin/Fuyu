import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { messagesV1, systemContextV1, type ServiceClient } from "@fuyu/plugin-services";
import { bindLocale } from "./locale.ts";
import {
  METHODS,
  TOPICS,
  advanceHealth,
  applySettingsPatch,
  completeEyeRest,
  isWaterGoalMet,
  logWaterCup,
  markStoodUp,
  pauseReasonOf,
  setManualPaused,
  snoozeReminder,
  startEyeRest,
  type HealthSettingsPatch,
  type HealthSnapshot,
  type ReminderKind,
} from "./model.ts";
import { readSettings, readState, writeSettings, writeState } from "./storage.ts";
import { COMMAND_TITLES, NOTICE_ACTIONS, text } from "./text.ts";

export const name = "@fuyu/health-reminders";
export const inject = ["clients", "commands", "messages/v1"];

const MAX_WAIT_MS = 60_000;
const SAVE_EVERY_MS = 60_000;
const PROBE_DELAY_MS = 2000;

function msUntilNextDay(now: number): number {
  const d = new Date(now);
  return Math.max(50, new Date(d.getFullYear(), d.getMonth(), d.getDate() + 1, 0, 0, 0, 50).getTime() - now);
}

function isReminderKind(value: unknown): value is ReminderKind {
  return value === "sedentary" || value === "water" || value === "eyeCare";
}

function kindFromSource(source: string): ReminderKind | null {
  if (source.endsWith(":sedentary")) return "sedentary";
  if (source.endsWith(":water")) return "water";
  if (source.endsWith(":eyeCare")) return "eyeCare";
  return null;
}

export function apply(ctx: Context) {
  bindLocale(ctx);
  const messages = ctx.services.get(messagesV1);
  const configFile = join(ctx.dataDir, "config.json");
  const stateFile = join(ctx.dataDir, "state.json");

  let settings = readSettings(configFile);
  let state = readState(stateFile, Date.now());
  let lastSavedAt = Date.now();
  let idleAvailable: boolean | null = null;
  let idleSinceMs: number | null = null;
  let locked = false;
  let pendingSleepMs = 0;
  let cancelTimer: (() => Promise<void>) | null = null;

  let systemClient: ServiceClient<typeof systemContextV1> | null = null;
  try {
    systemClient = ctx.services.get(systemContextV1);
  } catch {
    systemClient = null;
    idleAvailable = false;
  }

  function snapshot(at = Date.now()): HealthSnapshot {
    return { at, settings, state, idleAvailable };
  }

  function persistState(now = Date.now()) {
    lastSavedAt = now;
    writeState(stateFile, state);
  }

  function publish(at = Date.now()): HealthSnapshot {
    const next = snapshot(at);
    ctx.clients.publish(TOPICS.snapshot, next);
    return next;
  }

  function effectiveIdleSeconds(now: number): number | null {
    if (idleSinceMs === null) return 0;
    return Math.max(0, Math.floor((now - idleSinceMs) / 1000));
  }

  function snoozeMinutesOf(kind: ReminderKind): number {
    if (kind === "sedentary") return settings.sedentary.snoozeMinutes;
    if (kind === "water") return settings.water.snoozeMinutes;
    return settings.eyeCare.snoozeMinutes;
  }

  function notifyDue(kind: ReminderKind, at: number) {
    const title = text.dueTitle(kind);
    const body = text.dueBody(kind, {
      intervalMinutes: settings.sedentary.intervalMinutes,
      cups: state.water.cupsToday,
      goal: settings.water.dailyGoalCups,
      restSeconds: settings.eyeCare.restSeconds,
    });
    const actions = [text.noticePrimary(kind), text.noticeSnooze(kind, snoozeMinutesOf(kind))];
    void messages
      .notify({
        source: `${name}:${kind}`,
        pluginId: name,
        title,
        body,
        durationMs: 12_000,
        actions,
      })
      .catch(() => {});
    if (settings.sound && !(settings.pauseOnQuiet && state.quiet)) {
      ctx.clients.publish(TOPICS.chime, { at, kind });
    }
  }

  function clearTimer() {
    if (!cancelTimer) return;
    const stop = cancelTimer;
    cancelTimer = null;
    void stop();
  }

  function nextWakeDelay(now: number): number | null {
    const waterMuted = settings.water.quietAfterGoal && isWaterGoalMet(state, settings);
    const waterActive = settings.water.enabled && !waterMuted;
    const anyEnabled = settings.sedentary.enabled || waterActive || settings.eyeCare.enabled;
    const hasDayData = state.water.cupsToday > 0 || state.standsToday > 0 || state.eyeRestsToday > 0;
    const resting = !locked && !state.away && state.eyeCare.restingUntil !== null;
    if (!anyEnabled && !hasDayData && !resting) return null;

    let best = msUntilNextDay(now);
    if (resting && state.eyeCare.restingUntil !== null) {
      best = Math.min(best, Math.max(0, state.eyeCare.restingUntil - now));
    }
    if (idleAvailable === true && idleSinceMs !== null && !state.away && !locked) {
      const idleDue = settings.sedentary.idleResetMinutes * 60_000 - Math.max(0, now - idleSinceMs);
      best = Math.min(best, Math.max(0, idleDue));
    }
    if (pauseReasonOf(state, settings) === null) {
      if (settings.sedentary.enabled && state.sedentary.dueAt === null) {
        const left = state.sedentary.snoozedUntil !== null
          ? state.sedentary.snoozedUntil - now
          : settings.sedentary.intervalMinutes * 60_000 - state.sedentary.elapsedMs;
        best = Math.min(best, Math.max(0, left));
      }
      if (waterActive && state.water.dueAt === null) {
        const left = state.water.snoozedUntil !== null
          ? state.water.snoozedUntil - now
          : settings.water.intervalMinutes * 60_000 - state.water.elapsedMs;
        best = Math.min(best, Math.max(0, left));
      }
      if (settings.eyeCare.enabled && state.eyeCare.restingUntil === null && state.eyeCare.dueAt === null) {
        const left = state.eyeCare.snoozedUntil !== null
          ? state.eyeCare.snoozedUntil - now
          : settings.eyeCare.intervalMinutes * 60_000 - state.eyeCare.elapsedMs;
        best = Math.min(best, Math.max(0, left));
      }
    }
    return Math.max(10, Math.min(MAX_WAIT_MS, best));
  }

  function schedule(now = Date.now()) {
    clearTimer();
    const delay = nextWakeDelay(now);
    if (delay === null) return;
    const stop = ctx.setTimeout(() => {
      cancelTimer = null;
      const at = Date.now();
      step(at, false, false);
      schedule(at);
    }, delay);
    (stop as { unref?: () => void }).unref?.();
    cancelTimer = stop;
  }

  function step(now = Date.now(), forceSave = false, forcePublish = false) {
    const prevDate = state.date;
    const prevAway = state.away;
    const prevLocked = state.locked;
    const prevResting = state.eyeCare.restingUntil;
    const prevRests = state.eyeRestsToday;
    const prevTickAt = state.lastTickAt;
    const sleptMs = pendingSleepMs;
    pendingSleepMs = 0;
    const result = advanceHealth(state, settings, now, {
      quiet: state.quiet,
      idleSeconds: idleAvailable === true ? effectiveIdleSeconds(now) : null,
      locked,
      sleptMs,
    });
    state = result.state;
    if (now < lastSavedAt) lastSavedAt = now;
    const changed =
      result.triggered.length > 0 ||
      result.resetByAway ||
      state.date !== prevDate ||
      state.away !== prevAway ||
      state.locked !== prevLocked ||
      state.eyeCare.restingUntil !== prevResting ||
      state.eyeRestsToday !== prevRests;
    const clockShifted = now < prevTickAt || now - prevTickAt > MAX_WAIT_MS + 5_000;
    if (forceSave || changed || now - lastSavedAt >= SAVE_EVERY_MS) {
      persistState(now);
    }
    if (forcePublish || changed || clockShifted) {
      publish(now);
    }
    for (const kind of result.triggered) {
      notifyDue(kind, now);
    }
  }

  function onStand(): HealthSnapshot {
    const now = Date.now();
    step(now, false, false);
    state = markStoodUp(state, now);
    persistState(now);
    schedule(now);
    return publish(now);
  }

  function onLogWater(delta = 1): HealthSnapshot {
    const now = Date.now();
    step(now, false, false);
    state = logWaterCup(state, settings, delta, now);
    persistState(now);
    schedule(now);
    return publish(now);
  }

  function onStartEyeRest(): HealthSnapshot {
    const now = Date.now();
    step(now, false, false);
    state = startEyeRest(state, settings, now);
    persistState(now);
    schedule(now);
    return publish(now);
  }

  function onCompleteEyeRest(): HealthSnapshot {
    const now = Date.now();
    step(now, false, false);
    state = completeEyeRest(state, now);
    persistState(now);
    schedule(now);
    return publish(now);
  }

  function onSnooze(kind: ReminderKind): HealthSnapshot {
    const now = Date.now();
    step(now, false, false);
    state = snoozeReminder(state, settings, kind, now);
    persistState(now);
    schedule(now);
    return publish(now);
  }

  function onSetPaused(paused: boolean): HealthSnapshot {
    const now = Date.now();
    step(now, false, false);
    state = setManualPaused(state, paused, now);
    persistState(now);
    schedule(now);
    return publish(now);
  }

  function onSetSettings(patch?: HealthSettingsPatch): HealthSnapshot {
    const now = Date.now();
    const next = applySettingsPatch(settings, patch);
    writeSettings(configFile, next);
    settings = next;
    step(now, true, true);
    schedule(now);
    return snapshot(now);
  }

  function onReportQuiet(quiet: boolean): HealthSnapshot {
    const now = Date.now();
    if (state.quiet === quiet) return snapshot(now);
    step(now, false, false);
    state = { ...state, quiet, lastTickAt: now };
    step(now, false, true);
    schedule(now);
    return snapshot(now);
  }

  if (systemClient) {
    const client = systemClient;
    try {
      client.on("idle", ({ idle, seconds }) => {
        const now = Date.now();
        idleAvailable = true;
        idleSinceMs = idle ? now - Math.max(0, seconds) * 1000 : null;
        step(now, false, false);
        schedule(now);
      });
      client.on("lock", ({ locked: isLocked }) => {
        const now = Date.now();
        idleAvailable = true;
        locked = isLocked;
        step(now, false, true);
        schedule(now);
      });
      client.on("sleep", ({ asleep, since }) => {
        const now = Date.now();
        idleAvailable = true;
        if (!asleep && typeof since === "number" && Number.isFinite(since)) {
          pendingSleepMs = Math.max(pendingSleepMs, now - since);
          step(now, false, true);
          schedule(now);
        }
      });
      ctx.setTimeout(() => {
        client
          .snapshot()
          .then((snap) => {
            const now = Date.now();
            idleAvailable = true;
            if (typeof snap?.locked === "boolean") locked = snap.locked;
            if (snap?.idle?.idle) {
              idleSinceMs = now - Math.max(0, snap.idle.seconds) * 1000;
            }
            step(now, false, true);
            schedule(now);
          })
          .catch(() => {
            idleAvailable = false;
            publish();
          });
      }, PROBE_DELAY_MS);
    } catch {
      idleAvailable = false;
    }
  }

  messages.on("action", ({ pluginId, source, action }) => {
    if (pluginId !== name) return;
    const fromSource = kindFromSource(source);
    if (NOTICE_ACTIONS.stand.includes(action as (typeof NOTICE_ACTIONS.stand)[number])) {
      onStand();
    } else if (NOTICE_ACTIONS.drink.includes(action as (typeof NOTICE_ACTIONS.drink)[number])) {
      onLogWater(1);
    } else if (NOTICE_ACTIONS.eyeRestDone.includes(action as (typeof NOTICE_ACTIONS.eyeRestDone)[number])) {
      onCompleteEyeRest();
    } else if (fromSource && NOTICE_ACTIONS.snoozePrefixes.some((prefix) => action.startsWith(prefix))) {
      onSnooze(fromSource);
    }
  });

  schedule();

  ctx.commands.register("drink", () => onLogWater(1), { title: COMMAND_TITLES.drink });
  ctx.commands.register("stand", () => onStand(), { title: COMMAND_TITLES.stand });
  ctx.commands.register("eyeRestDone", () => onCompleteEyeRest(), { title: COMMAND_TITLES.eyeRestDone });
  ctx.commands.register("togglePause", () => onSetPaused(!state.manualPaused), { title: COMMAND_TITLES.togglePause });

  ctx.clients.handle(METHODS.snapshot, () => {
    const now = Date.now();
    step(now, false, false);
    schedule(now);
    return snapshot(now);
  });
  ctx.clients.handle(METHODS.setSettings, (params?: HealthSettingsPatch) => onSetSettings(params));
  ctx.clients.handle(METHODS.stand, () => onStand());
  ctx.clients.handle(METHODS.logWater, (params?: { delta?: number }) => onLogWater(typeof params?.delta === "number" ? params.delta : 1));
  ctx.clients.handle(METHODS.startEyeRest, () => onStartEyeRest());
  ctx.clients.handle(METHODS.completeEyeRest, () => onCompleteEyeRest());
  ctx.clients.handle(METHODS.snooze, (params?: { kind?: unknown }) => (isReminderKind(params?.kind) ? onSnooze(params.kind) : snapshot()));
  ctx.clients.handle(METHODS.setPaused, (params?: { paused?: boolean }) => onSetPaused(Boolean(params?.paused)));
  ctx.clients.handle(METHODS.reportQuiet, (params?: { quiet?: boolean }) => onReportQuiet(Boolean(params?.quiet)));
}
