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
  logWaterCup,
  markStoodUp,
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

const TICK_MS = 1000;
const SAVE_EVERY_MS = 60_000;
const PROBE_DELAY_MS = 2000;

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

  function step(now = Date.now(), forceSave = false) {
    const sleptMs = pendingSleepMs;
    pendingSleepMs = 0;
    const result = advanceHealth(state, settings, now, {
      quiet: state.quiet,
      idleSeconds: idleAvailable === true ? effectiveIdleSeconds(now) : null,
      locked,
      sleptMs,
    });
    state = result.state;
    if (forceSave || result.triggered.length > 0 || result.resetByAway || now - lastSavedAt >= SAVE_EVERY_MS) {
      persistState(now);
    }
    publish(now);
    for (const kind of result.triggered) {
      notifyDue(kind, now);
    }
  }

  function onStand(): HealthSnapshot {
    const now = Date.now();
    state = markStoodUp(state, now);
    persistState(now);
    return publish(now);
  }

  function onLogWater(delta = 1): HealthSnapshot {
    const now = Date.now();
    state = logWaterCup(state, settings, delta, now);
    persistState(now);
    return publish(now);
  }

  function onStartEyeRest(): HealthSnapshot {
    const now = Date.now();
    state = startEyeRest(state, settings, now);
    persistState(now);
    return publish(now);
  }

  function onCompleteEyeRest(): HealthSnapshot {
    const now = Date.now();
    state = completeEyeRest(state, now);
    persistState(now);
    return publish(now);
  }

  function onSnooze(kind: ReminderKind): HealthSnapshot {
    const now = Date.now();
    state = snoozeReminder(state, settings, kind, now);
    persistState(now);
    return publish(now);
  }

  function onSetPaused(paused: boolean): HealthSnapshot {
    const now = Date.now();
    state = setManualPaused(state, paused, now);
    persistState(now);
    return publish(now);
  }

  function onSetSettings(patch?: HealthSettingsPatch): HealthSnapshot {
    const now = Date.now();
    settings = applySettingsPatch(settings, patch);
    writeSettings(configFile, settings);
    step(now, true);
    return snapshot(now);
  }

  function onReportQuiet(quiet: boolean): HealthSnapshot {
    const now = Date.now();
    if (state.quiet === quiet) return snapshot(now);
    state = { ...state, quiet, lastTickAt: now };
    step(now, false);
    return snapshot(now);
  }

  if (systemClient) {
    const client = systemClient;
    try {
      client.on("idle", ({ idle, seconds }) => {
        idleAvailable = true;
        idleSinceMs = idle ? Date.now() - Math.max(0, seconds) * 1000 : null;
      });
      client.on("lock", ({ locked: isLocked }) => {
        idleAvailable = true;
        locked = isLocked;
        step(Date.now(), false);
      });
      client.on("sleep", ({ asleep, since }) => {
        idleAvailable = true;
        if (!asleep && typeof since === "number" && Number.isFinite(since)) {
          pendingSleepMs = Math.max(pendingSleepMs, Date.now() - since);
          step(Date.now(), false);
        }
      });
      ctx.setTimeout(() => {
        client
          .snapshot()
          .then((snap) => {
            idleAvailable = true;
            if (typeof snap?.locked === "boolean") locked = snap.locked;
            if (snap?.idle?.idle) {
              idleSinceMs = Date.now() - Math.max(0, snap.idle.seconds) * 1000;
            }
            publish();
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

  ctx.setInterval(() => step(Date.now(), false), TICK_MS);

  ctx.commands.register("drink", () => onLogWater(1), { title: COMMAND_TITLES.drink });
  ctx.commands.register("stand", () => onStand(), { title: COMMAND_TITLES.stand });
  ctx.commands.register("eyeRestDone", () => onCompleteEyeRest(), { title: COMMAND_TITLES.eyeRestDone });
  ctx.commands.register("togglePause", () => onSetPaused(!state.manualPaused), { title: COMMAND_TITLES.togglePause });

  ctx.clients.handle(METHODS.snapshot, () => snapshot());
  ctx.clients.handle(METHODS.setSettings, (params?: HealthSettingsPatch) => onSetSettings(params));
  ctx.clients.handle(METHODS.stand, () => onStand());
  ctx.clients.handle(METHODS.logWater, (params?: { delta?: number }) => onLogWater(typeof params?.delta === "number" ? params.delta : 1));
  ctx.clients.handle(METHODS.startEyeRest, () => onStartEyeRest());
  ctx.clients.handle(METHODS.completeEyeRest, () => onCompleteEyeRest());
  ctx.clients.handle(METHODS.snooze, (params?: { kind?: unknown }) => (isReminderKind(params?.kind) ? onSnooze(params.kind) : snapshot()));
  ctx.clients.handle(METHODS.setPaused, (params?: { paused?: boolean }) => onSetPaused(Boolean(params?.paused)));
  ctx.clients.handle(METHODS.reportQuiet, (params?: { quiet?: boolean }) => onReportQuiet(Boolean(params?.quiet)));
}
