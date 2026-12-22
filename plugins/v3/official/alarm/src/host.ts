import { randomUUID } from "node:crypto";
import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { bindLocale, currentLocale } from "./locale.ts";
import {
  MAX_ALARMS,
  METHODS,
  TOPICS,
  minuteKey,
  missedAlarms,
  nextAlarmDueAt,
  normalizeDraft,
  sampleAlarms,
  shouldFireAlarm,
  sortSnoozes,
  type AlarmItem,
  type AlarmSnapshot,
  type RingPayload,
  type RingingAlarm,
} from "./model.ts";
import { createNotices } from "./notices.ts";
import { normalizeSettings } from "./settingsModel.ts";
import { readStored, writeStored } from "./storage.ts";
import { text } from "./text.ts";

export const name = "@fuyu/alarm";
export const inject = ["clients", "commands", "messages/v1"];

const CHIME_EVERY_MS = 3200;
const GAP_MS = 90_000;
const SEEN_SAVE_MS = 60_000;
const MAX_WAIT_MS = 60_000;

const sortAlarms = (alarms: AlarmItem[]) => alarms.sort((a, b) => a.time.localeCompare(b.time));

export function apply(ctx: Context) {
  bindLocale(ctx);
  const announce = createNotices(ctx, name, {
    snooze: () => snoozeAlarm(ringing ?? lastRung),
    dismiss: () => {
      if (ringing) dismiss();
    },
  });
  const stateFile = join(ctx.dataDir, "alarms.json");
  const zh = () => currentLocale() === "zh-CN";
  const stored = readStored(stateFile, zh());

  let ringing: RingingAlarm | null = null;
  let lastRung: RingingAlarm | null = null;
  let lastChimeAt = 0;
  let lastTickAt = Date.now();
  let lastSeenSavedAt = 0;
  let cancelTimer: (() => Promise<void>) | null = null;
  let watchingClock = false;

  function saveStrict() {
    writeStored(ctx.dataDir, stateFile, stored);
  }

  function save() {
    try {
      saveStrict();
    } catch {
      void 0;
    }
  }

  function snapshot(at = Date.now()): AlarmSnapshot {
    return { alarms: stored.alarms, ringing, snoozed: stored.snoozes[0] ?? null, settings: stored.settings, sample: Boolean(stored.sample), at };
  }

  function publish(at = Date.now()) {
    ctx.clients.publish(TOPICS.snapshot, snapshot(at));
  }

  function ring(entry: RingingAlarm) {
    const payload: RingPayload = {
      ...entry,
      volume: stored.settings.volume,
      fadeIn: stored.settings.fadeIn,
      ringMs: stored.settings.ringSeconds * 1000,
    };
    ctx.clients.publish(TOPICS.ring, payload);
  }

  function titleOf(entry: { label: string; time: string }) {
    return entry.label || (zh() ? `闹钟 ${entry.time}` : `Alarm ${entry.time}`);
  }

  function listOf(entries: { label: string; time: string }[]) {
    return entries.map((entry) => `${entry.time}${entry.label ? ` ${entry.label}` : ""}`).join(zh() ? "、" : ", ");
  }

  function triggerAlarm(entry: { id: string; label: string; time: string; tone: RingingAlarm["tone"] }, at: number) {
    ringing = { ...entry, firedAt: at };
    lastRung = ringing;
    lastChimeAt = at;
    publish(at);
    ring(ringing);
    void announce({
      id: entry.id,
      title: titleOf(entry),
      body: zh() ? `时间到了（${entry.time}）` : `It is ${entry.time}`,
      at,
      actions: [text.snooze(stored.settings.snoozeMinutes), text.dismiss],
    });
  }

  function afterOnce(alarm: AlarmItem) {
    if (alarm.days.length > 0) return;
    if (stored.settings.onceAfter === "delete") {
      stored.alarms = stored.alarms.filter((item) => item.id !== alarm.id);
    } else {
      alarm.enabled = false;
    }
  }

  function reportMissed(from: number, to: number) {
    if (!stored.settings.catchUp) return;
    const missed = missedAlarms(stored.alarms, from, to);
    if (missed.length === 0) return;
    for (const entry of missed) {
      entry.alarm.lastFiredMinute = entry.key;
      afterOnce(entry.alarm);
    }
    save();
    publish();
    const title = zh() ? "错过的闹钟" : missed.length > 1 ? "Missed alarms" : "Missed alarm";
    void announce({ id: "missed", title, body: listOf(missed.map((entry) => entry.alarm)), at: to });
  }

  function minuteStart(at: number) {
    return at - (at % 60_000) - 1;
  }

  function clearTimer() {
    if (!cancelTimer) return;
    const stop = cancelTimer;
    cancelTimer = null;
    void stop();
  }

  function hasScheduledWork(): boolean {
    return ringing !== null || stored.snoozes.length > 0 || stored.alarms.some((alarm) => alarm.enabled);
  }

  function nextDueAt(at: number): number | null {
    let due: number | null = null;
    const consider = (candidate: number | null) => {
      if (candidate !== null && (due === null || candidate < due)) due = candidate;
    };
    if (ringing) {
      consider(ringing.firedAt + stored.settings.ringSeconds * 1000);
      consider(lastChimeAt + CHIME_EVERY_MS);
    }
    if (stored.snoozes.length > 0) consider(stored.snoozes[0].dueAt);
    const next = nextAlarmDueAt(stored.alarms, at);
    if (next) consider(next.dueAt);
    return due;
  }

  function schedule(at = Date.now()) {
    clearTimer();
    const due = nextDueAt(at);
    if (due === null) {
      watchingClock = false;
      return;
    }
    if (!watchingClock) {
      watchingClock = true;
      lastTickAt = at;
    }
    const delay = Math.max(10, Math.min(MAX_WAIT_MS, due - at));
    const stop = ctx.setTimeout(() => {
      cancelTimer = null;
      tick();
    }, delay);
    (stop as { unref?: () => void }).unref?.();
    cancelTimer = stop;
  }

  function syncClock(at: number): boolean {
    let dirty = false;
    if (at < lastTickAt) {
      const shift = at - lastTickAt;
      if (ringing) ringing = { ...ringing, firedAt: ringing.firedAt + shift };
      if (lastChimeAt > 0) lastChimeAt += shift;
      const currentKey = minuteKey(at).key;
      for (const alarm of stored.alarms) {
        if (alarm.lastFiredMinute !== null && alarm.lastFiredMinute > currentKey) {
          alarm.lastFiredMinute = null;
          dirty = true;
        }
      }
      lastSeenSavedAt = at;
      stored.lastSeenAt = hasScheduledWork() ? at : null;
      dirty = true;
    } else if (watchingClock && at - lastTickAt > GAP_MS) {
      reportMissed(lastTickAt, minuteStart(at));
    }
    lastTickAt = at;
    if (hasScheduledWork() && (lastSeenSavedAt === 0 || at < lastSeenSavedAt || at - lastSeenSavedAt >= SEEN_SAVE_MS)) {
      lastSeenSavedAt = at;
      stored.lastSeenAt = at;
      dirty = true;
    }
    return dirty;
  }

  function startup() {
    const at = Date.now();
    lastTickAt = at;
    if (stored.lastSeenAt !== null) reportMissed(stored.lastSeenAt, minuteStart(at));
    const overdue = stored.snoozes.filter((item) => item.dueAt <= at);
    if (overdue.length > 0) {
      stored.snoozes = stored.snoozes.filter((item) => item.dueAt > at);
      save();
      if (stored.settings.catchUp) {
        void announce({ id: "missed", title: zh() ? "错过的闹钟" : "Missed alarm", body: listOf(overdue.map((item) => item.alarm)), at });
      }
    }
    if (hasScheduledWork()) {
      watchingClock = true;
      lastSeenSavedAt = at;
      stored.lastSeenAt = at;
      save();
    }
  }

  function tick() {
    const at = Date.now();
    if (syncClock(at)) save();

    if (ringing) {
      if (at - ringing.firedAt >= stored.settings.ringSeconds * 1000) {
        ringing = null;
        publish(at);
      } else if (at - lastChimeAt >= CHIME_EVERY_MS) {
        lastChimeAt = at;
        ring(ringing);
      }
    }

    if (stored.snoozes.length > 0 && at >= stored.snoozes[0].dueAt) {
      const due = stored.snoozes[0].alarm;
      stored.snoozes = stored.snoozes.slice(1);
      save();
      triggerAlarm({ id: due.id, label: due.label, time: due.time, tone: due.tone }, at);
      schedule(at);
      return;
    }

    const current = minuteKey(at);
    for (const alarm of stored.alarms) {
      if (!shouldFireAlarm(alarm, at)) continue;
      alarm.lastFiredMinute = current.key;
      const entry = { id: alarm.id, label: alarm.label, time: alarm.time, tone: alarm.tone };
      afterOnce(alarm);
      save();
      triggerAlarm(entry, at);
      break;
    }

    schedule(at);
  }

  function silence(id: string) {
    if (ringing?.id === id) ringing = null;
    if (lastRung?.id === id) lastRung = null;
    stored.snoozes = stored.snoozes.filter((item) => item.alarm.id !== id);
  }

  function dismiss() {
    const at = Date.now();
    syncClock(at);
    if (ringing) ringing = null;
    else stored.snoozes = stored.snoozes.slice(1);
    lastRung = null;
    stored.lastSeenAt = hasScheduledWork() ? at : null;
    save();
    publish(at);
    schedule(at);
    return snapshot(at);
  }

  function snoozeAlarm(target: RingingAlarm | null) {
    const at = Date.now();
    syncClock(at);
    if (target) {
      const others = stored.snoozes.filter((item) => item.alarm.id !== target.id);
      stored.snoozes = sortSnoozes([...others, { dueAt: at + stored.settings.snoozeMinutes * 60_000, alarm: target }]);
      ringing = null;
      lastRung = null;
      stored.lastSeenAt = at;
      save();
      publish(at);
      schedule(at);
    }
    return snapshot(at);
  }

  const idOf = (params: unknown) =>
    params && typeof params === "object" && typeof (params as { id?: unknown }).id === "string" ? (params as { id: string }).id : "";

  function mutate(change: () => void) {
    const at = Date.now();
    syncClock(at);
    const before = JSON.parse(JSON.stringify(stored)) as typeof stored;
    change();
    stored.lastSeenAt = hasScheduledWork() ? at : null;
    try {
      saveStrict();
    } catch (error) {
      stored.alarms = before.alarms;
      stored.settings = before.settings;
      stored.snoozes = before.snoozes;
      stored.lastSeenAt = before.lastSeenAt;
      if (before.sample) stored.sample = true;
      else delete stored.sample;
      throw error;
    }
    if (stored.lastSeenAt !== null) lastSeenSavedAt = at;
    publish(at);
    schedule(at);
    return snapshot(at);
  }

  startup();
  schedule();

  ctx.clients.handle(METHODS.snapshot, () => snapshot());

  ctx.clients.handle(METHODS.add, (params?: unknown) => {
    const draft = normalizeDraft(params, stored.settings.defaultTone);
    if (!draft || stored.alarms.length >= MAX_ALARMS) return snapshot();
    return mutate(() => {
      stored.alarms.push({ id: randomUUID(), ...draft, enabled: true, lastFiredMinute: null });
      delete stored.sample;
      sortAlarms(stored.alarms);
    });
  });

  ctx.clients.handle(METHODS.update, (params?: unknown) => {
    const id = idOf(params);
    const alarm = stored.alarms.find((item) => item.id === id);
    const draft = normalizeDraft(params, alarm?.tone ?? stored.settings.defaultTone);
    if (!alarm || !draft) return snapshot();
    return mutate(() => {
      const rescheduled = alarm.time !== draft.time || alarm.days.join() !== draft.days.join();
      Object.assign(alarm, draft);
      if (rescheduled) {
        alarm.enabled = true;
        alarm.lastFiredMinute = null;
      }
      delete stored.sample;
      sortAlarms(stored.alarms);
    });
  });

  ctx.clients.handle(METHODS.toggle, (params?: unknown) => {
    const id = idOf(params);
    return mutate(() => {
      for (const alarm of stored.alarms) {
        if (alarm.id !== id) continue;
        alarm.enabled = !alarm.enabled;
        if (!alarm.enabled) silence(id);
        else if (alarm.lastFiredMinute !== minuteKey(Date.now()).key) alarm.lastFiredMinute = null;
      }
      delete stored.sample;
    });
  });

  ctx.clients.handle(METHODS.remove, (params?: unknown) => {
    const id = idOf(params);
    return mutate(() => {
      stored.alarms = stored.alarms.filter((item) => item.id !== id);
      silence(id);
      delete stored.sample;
    });
  });

  ctx.clients.handle(METHODS.restoreSample, () =>
    mutate(() => {
      stored.alarms = sampleAlarms(zh(), stored.settings.defaultTone);
      stored.sample = true;
    }),
  );

  ctx.clients.handle(METHODS.dismiss, dismiss);
  ctx.clients.handle(METHODS.snooze, () => snoozeAlarm(ringing));

  ctx.clients.handle(METHODS.setSettings, (params?: unknown) =>
    mutate(() => {
      const patch = params && typeof params === "object" ? params : {};
      stored.settings = normalizeSettings({ ...stored.settings, ...patch }, stored.settings);
    }),
  );

  ctx.commands.register("dismiss", () => dismiss(), {
    title: { "zh-CN": "停止闹钟响铃", en: "Dismiss ringing alarm" },
  });
  ctx.commands.register("snooze", () => snoozeAlarm(ringing), {
    title: { "zh-CN": "闹钟贪睡", en: "Snooze ringing alarm" },
  });
}
