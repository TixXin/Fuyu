import type { AlarmSettings } from "./settingsModel.ts";

export type AlarmTone = "chime" | "bell" | "digital" | "mute";

export const ALARM_TONES: readonly AlarmTone[] = ["chime", "bell", "digital", "mute"];

export type AlarmItem = {
  id: string;
  time: string;
  label: string;
  days: number[];
  tone: AlarmTone;
  enabled: boolean;
  lastFiredMinute: string | null;
};

export type RingingAlarm = {
  id: string;
  label: string;
  time: string;
  tone: AlarmTone;
  firedAt: number;
};

export type RingPayload = RingingAlarm & {
  volume: number;
  fadeIn: boolean;
  ringMs: number;
};

export type SnoozedAlarm = {
  dueAt: number;
  alarm: RingingAlarm;
};

export type AlarmSnapshot = {
  alarms: AlarmItem[];
  ringing: RingingAlarm | null;
  snoozed: SnoozedAlarm | null;
  settings: AlarmSettings;
  sample?: boolean;
  at: number;
};

export type AlarmDraft = {
  time: string;
  label: string;
  days: number[];
  tone: AlarmTone;
};

export const MAX_ALARMS = 40;
export const MAX_LABEL = 60;

export const TOPICS = {
  snapshot: "alarm:snapshot",
  ring: "alarm:ring",
} as const;

export const METHODS = {
  snapshot: "alarm:get",
  add: "alarm:add",
  update: "alarm:update",
  toggle: "alarm:toggle",
  remove: "alarm:remove",
  dismiss: "alarm:dismiss",
  snooze: "alarm:snooze",
  setSettings: "alarm:set-settings",
  restoreSample: "alarm:restore-sample",
} as const;

export function sampleAlarms(zh: boolean, tone: AlarmTone = "chime"): AlarmItem[] {
  return [
    {
      id: "sample-morning",
      time: "08:30",
      label: zh ? "工作日早起" : "Morning wake-up",
      days: [1, 2, 3, 4, 5],
      tone,
      enabled: false,
      lastFiredMinute: null,
    },
    {
      id: "sample-evening",
      time: "18:30",
      label: zh ? "下班休息" : "Wrap up work",
      days: [1, 2, 3, 4, 5],
      tone,
      enabled: false,
      lastFiredMinute: null,
    },
  ];
}

export function isValidTime(value: string): boolean {
  return parseTime(value) !== null;
}

function parseTime(value: string): [number, number] | null {
  if (!/^\d{2}:\d{2}$/.test(value)) return null;
  const [h, m] = value.split(":").map(Number);
  return h >= 0 && h <= 23 && m >= 0 && m <= 59 ? [h, m] : null;
}

export function normalizeDays(days: unknown): number[] {
  if (!Array.isArray(days)) return [];
  const valid = days.filter((d): d is number => typeof d === "number" && Number.isInteger(d) && d >= 0 && d <= 6);
  return [...new Set(valid)].sort((a, b) => a - b);
}

export function normalizeTone(value: unknown, fallback: AlarmTone = "chime"): AlarmTone {
  return typeof value === "string" && (ALARM_TONES as readonly string[]).includes(value) ? (value as AlarmTone) : fallback;
}

const pad2 = (value: number) => String(value).padStart(2, "0");

export function minuteKey(at: number): { key: string; hhmm: string; day: number } {
  const dt = new Date(at);
  const y = dt.getFullYear();
  const mo = pad2(dt.getMonth() + 1);
  const d = pad2(dt.getDate());
  const hh = pad2(dt.getHours());
  const mm = pad2(dt.getMinutes());
  const hhmm = `${hh}:${mm}`;
  return { key: `${y}-${mo}-${d} ${hhmm}`, hhmm, day: dt.getDay() };
}

type DayOccurrence = {
  at: number;
  repeatAt: number | null;
  key: string;
  day: number;
  shifted: boolean;
};

function resolveDayOccurrence(baseYear: number, baseMonth: number, baseDate: number, h: number, m: number): DayOccurrence {
  const anchor = new Date(baseYear, baseMonth, baseDate, 12, 0, 0, 0);
  const y = anchor.getFullYear();
  const mo = anchor.getMonth();
  const d = anchor.getDate();
  const day = anchor.getDay();
  const targetKey = `${y}-${pad2(mo + 1)}-${pad2(d)} ${pad2(h)}:${pad2(m)}`;
  const raw = new Date(y, mo, d, h, m, 0, 0);
  if (raw.getFullYear() === y && raw.getMonth() === mo && raw.getDate() === d && raw.getHours() === h && raw.getMinutes() === m) {
    const first = raw.getTime();
    let repeatAt: number | null = null;
    for (const stepMs of [1_800_000, 3_600_000]) {
      const next = new Date(first + stepMs);
      if (next.getFullYear() === y && next.getMonth() === mo && next.getDate() === d && next.getHours() === h && next.getMinutes() === m) {
        repeatAt = next.getTime();
        break;
      }
    }
    return { at: first, repeatAt, key: targetKey, day, shifted: false };
  }
  let hi = Math.floor(raw.getTime() / 60_000) * 60_000;
  let lo = hi - 180 * 60_000;
  while (lo < hi) {
    const mid = lo + Math.floor((hi - lo) / 120_000) * 60_000;
    if (minuteKey(mid).key >= targetKey) hi = mid;
    else lo = mid + 60_000;
  }
  return { at: hi, repeatAt: null, key: minuteKey(hi).key, day, shifted: true };
}

export function shouldFireAlarm(alarm: AlarmItem, at: number): boolean {
  if (!alarm.enabled) return false;
  const parsed = parseTime(alarm.time);
  if (!parsed) return false;
  const current = minuteKey(at);
  if (alarm.lastFiredMinute === current.key) return false;
  if (alarm.time === current.hhmm) {
    return alarm.days.length === 0 || alarm.days.includes(current.day);
  }
  const dt = new Date(at);
  const minuteStart = at - (at % 60_000);
  for (const deltaDay of [0, -1]) {
    const occ = resolveDayOccurrence(dt.getFullYear(), dt.getMonth(), dt.getDate() + deltaDay, parsed[0], parsed[1]);
    if (!occ.shifted || occ.at !== minuteStart) continue;
    if (alarm.days.length > 0 && !alarm.days.includes(occ.day)) continue;
    return alarm.lastFiredMinute !== occ.key;
  }
  return false;
}

export function nextAlarmDueAt(alarms: readonly AlarmItem[], at: number, afterCurrentMinute = false): { alarm: AlarmItem; dueAt: number } | null {
  const dt = new Date(at);
  const year = dt.getFullYear();
  const month = dt.getMonth();
  const date = dt.getDate();
  const floor = at - (at % 60_000);
  const cutoff = afterCurrentMinute ? floor : at;
  let best: { alarm: AlarmItem; dueAt: number } | null = null;

  for (const alarm of alarms) {
    if (!alarm.enabled) continue;
    const parsed = parseTime(alarm.time);
    if (!parsed) continue;
    if (!afterCurrentMinute && shouldFireAlarm(alarm, at)) {
      return { alarm, dueAt: at };
    }
    for (let offsetDay = 0; offsetDay <= 8; offsetDay += 1) {
      const occ = resolveDayOccurrence(year, month, date + offsetDay, parsed[0], parsed[1]);
      if (alarm.days.length > 0 && !alarm.days.includes(occ.day)) continue;
      if (alarm.lastFiredMinute === occ.key && !afterCurrentMinute) continue;
      const candidate = occ.at > cutoff ? occ.at : occ.repeatAt !== null && occ.repeatAt > cutoff ? occ.repeatAt : null;
      if (candidate === null) continue;
      if (!best || candidate < best.dueAt) {
        best = { alarm, dueAt: candidate };
      }
      break;
    }
  }
  return best;
}

export function nextScheduledAlarm(alarms: readonly AlarmItem[], at: number): { alarm: AlarmItem; minutesAway: number; dueAt: number } | null {
  const found = nextAlarmDueAt(alarms, at, true);
  if (!found) return null;
  const floor = at - (at % 60_000);
  return {
    alarm: found.alarm,
    dueAt: found.dueAt,
    minutesAway: Math.max(1, Math.round((found.dueAt - floor) / 60_000)),
  };
}

export type MissedAlarm = { alarm: AlarmItem; at: number; key: string };

export function missedAlarms(alarms: readonly AlarmItem[], from: number, to: number): MissedAlarm[] {
  if (!(to > from)) return [];
  const end = new Date(to);
  const year = end.getFullYear();
  const month = end.getMonth();
  const date = end.getDate();
  const missed: MissedAlarm[] = [];
  for (const alarm of alarms) {
    if (!alarm.enabled) continue;
    const parsed = parseTime(alarm.time);
    if (!parsed) continue;
    for (let back = 0; back <= 8; back += 1) {
      const occ = resolveDayOccurrence(year, month, date - back, parsed[0], parsed[1]);
      if (occ.at > to) continue;
      if (occ.at <= from) break;
      if (alarm.days.length > 0 && !alarm.days.includes(occ.day)) continue;
      if (alarm.lastFiredMinute !== occ.key) missed.push({ alarm, at: occ.at, key: occ.key });
      break;
    }
  }
  return missed.sort((a, b) => a.at - b.at);
}

export function normalizeDraft(raw: unknown, fallbackTone: AlarmTone): AlarmDraft | null {
  const src = raw && typeof raw === "object" ? (raw as Record<string, unknown>) : {};
  const time = typeof src.time === "string" ? src.time.trim() : "";
  if (!isValidTime(time)) return null;
  return {
    time,
    label: typeof src.label === "string" ? src.label.trim().slice(0, MAX_LABEL) : "",
    days: normalizeDays(src.days),
    tone: normalizeTone(src.tone, fallbackTone),
  };
}

export function normalizeAlarms(raw: unknown, fallbackTone: AlarmTone): AlarmItem[] {
  if (!Array.isArray(raw)) return [];
  const out: AlarmItem[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const src = item as Record<string, unknown>;
    if (typeof src.id !== "string") continue;
    const draft = normalizeDraft(src, fallbackTone);
    if (!draft) continue;
    out.push({
      id: src.id,
      ...draft,
      enabled: src.enabled !== false,
      lastFiredMinute: typeof src.lastFiredMinute === "string" ? src.lastFiredMinute : null,
    });
    if (out.length >= MAX_ALARMS) break;
  }
  return out;
}

export function normalizeSnoozes(list: unknown, single: unknown): SnoozedAlarm[] {
  const byAlarm = new Map<string, SnoozedAlarm>();
  for (const raw of Array.isArray(list) ? list : [single]) {
    const snoozed = normalizeSnoozed(raw);
    if (snoozed) byAlarm.set(snoozed.alarm.id, snoozed);
  }
  return sortSnoozes([...byAlarm.values()]);
}

export function sortSnoozes(snoozes: SnoozedAlarm[]): SnoozedAlarm[] {
  return snoozes.sort((a, b) => a.dueAt - b.dueAt);
}

export function normalizeSnoozed(raw: unknown): SnoozedAlarm | null {
  if (!raw || typeof raw !== "object") return null;
  const src = raw as Record<string, unknown>;
  const alarm = src.alarm as Record<string, unknown> | undefined;
  if (typeof src.dueAt !== "number" || !Number.isFinite(src.dueAt) || !alarm || typeof alarm.id !== "string") return null;
  const time = typeof alarm.time === "string" && isValidTime(alarm.time) ? alarm.time : null;
  if (!time) return null;
  return {
    dueAt: src.dueAt,
    alarm: {
      id: alarm.id,
      time,
      label: typeof alarm.label === "string" ? alarm.label.slice(0, MAX_LABEL) : "",
      tone: normalizeTone(alarm.tone),
      firedAt: typeof alarm.firedAt === "number" ? alarm.firedAt : src.dueAt,
    },
  };
}
