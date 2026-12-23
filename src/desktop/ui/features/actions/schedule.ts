export type ScheduleTrigger =
  | { kind: "once"; runAt: number }
  | { kind: "interval"; everyMinutes: number; anchorAt?: number }
  | { kind: "daily"; hour: number; minute: number; weekdays?: number[] }
  | { kind: "cron"; expr: string };

export type ScheduleLastRunState = "done" | "failed" | "canceled" | "blocked";

export type ScheduleLastRun = {
  at: number;
  scheduledAt: number | null;
  state: ScheduleLastRunState;
  error: string | null;
  code?: string;
  catchUp: boolean;
};

export type ScheduleOffBy = "run" | "user" | "missed";

export type ScheduleRecord = {
  id: string;
  actionId: string;
  enabled: boolean;
  offBy?: ScheduleOffBy;
  trigger: ScheduleTrigger;
  catchUpMissed: boolean;
  notifyOnFailure: boolean;
  input?: string;
  createdAt: number;
  updatedAt: number;
  lastRun: ScheduleLastRun | null;
};

export type ScheduleInput = {
  id?: string;
  actionId: string;
  enabled?: boolean;
  trigger: ScheduleTrigger;
  catchUpMissed?: boolean;
  notifyOnFailure?: boolean;
  input?: string;
};

export type ParsedCron = {
  minute: Set<number>;
  hour: Set<number>;
  dom: Set<number>;
  month: Set<number>;
  dow: Set<number>;
  domWildcard: boolean;
  dowWildcard: boolean;
};

export type CronParseResult = { ok: true; fields: ParsedCron } | { ok: false; error: string };

export type ScheduleValidationError = { path: string; message: string };

export type ScheduleValidationResult =
  | { ok: true; value: Omit<ScheduleInput, "enabled" | "catchUpMissed" | "notifyOnFailure"> & { enabled: boolean; catchUpMissed: boolean; notifyOnFailure: boolean } }
  | { ok: false; errors: ScheduleValidationError[] };

export const MIN_INTERVAL_MINUTES = 1;
export const MAX_INTERVAL_MINUTES = 10_080;
export const MAX_SCHEDULE_INPUT_LENGTH = 4000;
const SCHEDULE_ID = /^[A-Za-z0-9_-]{1,64}$/;
const MINUTE_MS = 60_000;
const MAX_SCAN_DAYS = 366 * 9;

function parseCronField(raw: string, min: number, max: number, normalizeSeven = false): { values: Set<number>; wildcard: boolean } | { error: string } {
  const token = raw.trim();
  if (!token) return { error: "empty field" };
  const wildcard = token === "*";
  const values = new Set<number>();
  for (const part of token.split(",")) {
    const piece = part.trim();
    if (!piece) return { error: `empty list item in "${token}"` };
    const slashParts = piece.split("/");
    if (slashParts.length > 2) return { error: `invalid step "${piece}"` };
    const [rangePart, stepPart] = slashParts;
    let step = 1;
    if (stepPart !== undefined) {
      if (!/^\d+$/.test(stepPart)) return { error: `invalid step "${stepPart}"` };
      step = Number(stepPart);
      if (step <= 0) return { error: "step must be positive" };
    }
    let start: number;
    let end: number;
    if (rangePart === "*") {
      start = min;
      end = max;
    } else if (rangePart.includes("-")) {
      const bounds = rangePart.split("-");
      if (bounds.length !== 2 || !/^\d+$/.test(bounds[0]) || !/^\d+$/.test(bounds[1])) {
        return { error: `invalid range "${rangePart}"` };
      }
      start = Number(bounds[0]);
      end = Number(bounds[1]);
      if (start < min || end > max || start > end) {
        return { error: `range "${rangePart}" out of ${min}-${max}` };
      }
    } else {
      if (!/^\d+$/.test(rangePart)) return { error: `invalid number "${rangePart}"` };
      start = Number(rangePart);
      if (start < min || start > max) return { error: `value ${start} out of ${min}-${max}` };
      end = stepPart !== undefined ? max : start;
    }
    for (let value = start; value <= end; value += step) {
      values.add(normalizeSeven && value === 7 ? 0 : value);
    }
  }
  if (values.size === 0) return { error: `no matching values in "${token}"` };
  return { values, wildcard };
}

export function parseCron(expr: string): CronParseResult {
  if (typeof expr !== "string") return { ok: false, error: "cron expression must be a string" };
  const parts = expr.trim().split(/\s+/).filter(Boolean);
  if (parts.length !== 5) return { ok: false, error: "cron expression must have 5 fields (minute hour day month weekday)" };
  const minute = parseCronField(parts[0], 0, 59);
  if ("error" in minute) return { ok: false, error: `minute: ${minute.error}` };
  const hour = parseCronField(parts[1], 0, 23);
  if ("error" in hour) return { ok: false, error: `hour: ${hour.error}` };
  const dom = parseCronField(parts[2], 1, 31);
  if ("error" in dom) return { ok: false, error: `day of month: ${dom.error}` };
  const month = parseCronField(parts[3], 1, 12);
  if ("error" in month) return { ok: false, error: `month: ${month.error}` };
  const dow = parseCronField(parts[4], 0, 7, true);
  if ("error" in dow) return { ok: false, error: `day of week: ${dow.error}` };
  return {
    ok: true,
    fields: {
      minute: minute.values,
      hour: hour.values,
      dom: dom.values,
      month: month.values,
      dow: dow.values,
      domWildcard: dom.wildcard,
      dowWildcard: dow.wildcard,
    },
  };
}

function dayMatchesCron(fields: ParsedCron, day: Date): boolean {
  if (!fields.month.has(day.getUTCMonth() + 1)) return false;
  const domOk = fields.dom.has(day.getUTCDate());
  const dowOk = fields.dow.has(day.getUTCDay());
  if (fields.domWildcard && fields.dowWildcard) return true;
  if (fields.domWildcard) return dowOk;
  if (fields.dowWildcard) return domOk;
  return domOk || dowOk;
}

function cronTimesOn(fields: ParsedCron, day: Date): number[] {
  const [year, month, date] = [day.getUTCFullYear(), day.getUTCMonth(), day.getUTCDate()];
  return [...fields.hour].flatMap((hour) => [...fields.minute].map((minute) => new Date(year, month, date, hour, minute, 0, 0).getTime()));
}

function findCronOccurrence(fields: ParsedCron, fromMs: number, step: 1 | -1, pick: (times: number[]) => number[]): number | null {
  const from = new Date(fromMs);
  for (let offset = 0; offset <= MAX_SCAN_DAYS; offset += 1) {
    const day = new Date(Date.UTC(from.getFullYear(), from.getMonth(), from.getDate() + offset * step));
    const times = dayMatchesCron(fields, day) ? pick(cronTimesOn(fields, day)) : [];
    if (times.length > 0) return step === 1 ? Math.min(...times) : Math.max(...times);
  }
  return null;
}

const nextCronOccurrence = (fields: ParsedCron, afterMs: number) => findCronOccurrence(fields, afterMs, 1, (times) => times.filter((time) => time > afterMs));
const prevCronOccurrence = (fields: ParsedCron, atMs: number) => findCronOccurrence(fields, atMs, -1, (times) => times.filter((time) => time <= atMs));

function normalizeWeekdays(weekdays?: readonly number[]): number[] {
  if (!Array.isArray(weekdays) || weekdays.length === 0) return [];
  return [...new Set(weekdays.filter((d) => Number.isInteger(d) && d >= 0 && d <= 6))].sort((a, b) => a - b);
}

export function nextOccurrence(trigger: ScheduleTrigger, afterMs: number): number | null {
  if (!Number.isFinite(afterMs)) return null;
  if (trigger.kind === "once") {
    return Number.isFinite(trigger.runAt) && trigger.runAt > afterMs ? trigger.runAt : null;
  }
  if (trigger.kind === "interval") {
    if (!Number.isInteger(trigger.everyMinutes) || trigger.everyMinutes < MIN_INTERVAL_MINUTES || trigger.everyMinutes > MAX_INTERVAL_MINUTES) {
      return null;
    }
    const step = trigger.everyMinutes * MINUTE_MS;
    const anchor = typeof trigger.anchorAt === "number" && Number.isFinite(trigger.anchorAt) ? trigger.anchorAt : afterMs;
    if (afterMs < anchor) return anchor;
    const elapsed = afterMs - anchor;
    const steps = Math.floor(elapsed / step) + 1;
    return anchor + steps * step;
  }
  if (trigger.kind === "daily") {
    if (!Number.isInteger(trigger.hour) || trigger.hour < 0 || trigger.hour > 23) return null;
    if (!Number.isInteger(trigger.minute) || trigger.minute < 0 || trigger.minute > 59) return null;
    const days = normalizeWeekdays(trigger.weekdays);
    const base = new Date(afterMs);
    for (let offset = 0; offset <= 8; offset += 1) {
      const candidate = new Date(base.getFullYear(), base.getMonth(), base.getDate() + offset, trigger.hour, trigger.minute, 0, 0);
      if (candidate.getTime() <= afterMs) continue;
      if (days.length > 0 && !days.includes(candidate.getDay())) continue;
      return candidate.getTime();
    }
    return null;
  }
  if (trigger.kind === "cron") {
    const parsed = parseCron(trigger.expr);
    if (!parsed.ok) return null;
    return nextCronOccurrence(parsed.fields, afterMs);
  }
  return null;
}

export function prevOccurrence(trigger: ScheduleTrigger, atMs: number): number | null {
  if (!Number.isFinite(atMs)) return null;
  if (trigger.kind === "once") {
    return Number.isFinite(trigger.runAt) && trigger.runAt <= atMs ? trigger.runAt : null;
  }
  if (trigger.kind === "interval") {
    if (!Number.isInteger(trigger.everyMinutes) || trigger.everyMinutes < MIN_INTERVAL_MINUTES || trigger.everyMinutes > MAX_INTERVAL_MINUTES) {
      return null;
    }
    if (typeof trigger.anchorAt !== "number" || !Number.isFinite(trigger.anchorAt)) return null;
    const step = trigger.everyMinutes * MINUTE_MS;
    if (atMs < trigger.anchorAt + step) return null;
    const steps = Math.floor((atMs - trigger.anchorAt) / step);
    return trigger.anchorAt + steps * step;
  }
  if (trigger.kind === "daily") {
    if (!Number.isInteger(trigger.hour) || trigger.hour < 0 || trigger.hour > 23) return null;
    if (!Number.isInteger(trigger.minute) || trigger.minute < 0 || trigger.minute > 59) return null;
    const days = normalizeWeekdays(trigger.weekdays);
    const base = new Date(atMs);
    for (let offset = 0; offset <= 8; offset += 1) {
      const candidate = new Date(base.getFullYear(), base.getMonth(), base.getDate() - offset, trigger.hour, trigger.minute, 0, 0);
      if (candidate.getTime() > atMs) continue;
      if (days.length > 0 && !days.includes(candidate.getDay())) continue;
      return candidate.getTime();
    }
    return null;
  }
  if (trigger.kind === "cron") {
    const parsed = parseCron(trigger.expr);
    if (!parsed.ok) return null;
    return prevCronOccurrence(parsed.fields, atMs);
  }
  return null;
}

export function nextOccurrences(trigger: ScheduleTrigger, afterMs: number, count = 3): number[] {
  const results: number[] = [];
  let cursor = afterMs;
  for (let index = 0; index < count; index += 1) {
    const next = nextOccurrence(trigger, cursor);
    if (next === null) break;
    results.push(next);
    cursor = next;
  }
  return results;
}

export function enabledAfterEdit(
  before: { enabled: boolean; trigger: ScheduleTrigger; offBy?: ScheduleOffBy; updatedAt?: number; lastRun?: { scheduledAt: number | null } | null },
  trigger: ScheduleTrigger,
  nowMs: number,
): boolean {
  if (before.enabled) return true;
  if (before.trigger.kind !== "once" || before.offBy === "user") return false;
  const ranAt = before.lastRun?.scheduledAt;
  const finished = before.offBy === "run" || before.offBy === "missed" || (typeof ranAt === "number" && (ranAt === before.trigger.runAt || (before.updatedAt ?? 0) >= before.trigger.runAt));
  return finished && nextOccurrence(trigger, nowMs) !== null;
}

export function offByAfterSave(before: { enabled: boolean; offBy?: ScheduleOffBy } | null, enabled: boolean): ScheduleOffBy | undefined {
  if (enabled) return undefined;
  return before && !before.enabled ? before.offBy : "user";
}

export function latestDueBefore(trigger: ScheduleTrigger, sinceMs: number, nowMs: number): number | null {
  if (!Number.isFinite(sinceMs) || !Number.isFinite(nowMs) || nowMs <= sinceMs) return null;
  const prev = prevOccurrence(trigger, nowMs);
  if (prev === null || prev <= sinceMs) return null;
  return prev;
}

export function validateScheduleInput(raw: unknown): ScheduleValidationResult {
  const errors: ScheduleValidationError[] = [];
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
    return { ok: false, errors: [{ path: "", message: "schedule must be an object" }] };
  }
  const obj = raw as Record<string, unknown>;
  const id = obj.id;
  if (id !== undefined && (typeof id !== "string" || !SCHEDULE_ID.test(id))) {
    errors.push({ path: "id", message: "must be 1-64 letters, digits, - or _" });
  }
  const actionId = typeof obj.actionId === "string" ? obj.actionId.trim() : "";
  if (!actionId) errors.push({ path: "actionId", message: "actionId is required" });
  const enabled = obj.enabled === undefined ? true : obj.enabled;
  if (typeof enabled !== "boolean") errors.push({ path: "enabled", message: "enabled must be a boolean" });
  const catchUpMissed = obj.catchUpMissed === undefined ? false : obj.catchUpMissed;
  if (typeof catchUpMissed !== "boolean") errors.push({ path: "catchUpMissed", message: "catchUpMissed must be a boolean" });
  const notifyOnFailure = obj.notifyOnFailure === undefined ? true : obj.notifyOnFailure;
  if (typeof notifyOnFailure !== "boolean") errors.push({ path: "notifyOnFailure", message: "notifyOnFailure must be a boolean" });
  const input = obj.input;
  if (input !== undefined && (typeof input !== "string" || input.length > MAX_SCHEDULE_INPUT_LENGTH)) {
    errors.push({ path: "input", message: `input must be a string up to ${MAX_SCHEDULE_INPUT_LENGTH} characters` });
  }

  let trigger: ScheduleTrigger | null = null;
  const rawTrigger = obj.trigger;
  if (!rawTrigger || typeof rawTrigger !== "object" || Array.isArray(rawTrigger)) {
    errors.push({ path: "trigger", message: "trigger must be an object" });
  } else {
    const t = rawTrigger as Record<string, unknown>;
    if (t.kind === "once") {
      if (typeof t.runAt !== "number" || !Number.isFinite(t.runAt) || t.runAt <= 0) {
        errors.push({ path: "trigger.runAt", message: "runAt must be a positive timestamp" });
      } else {
        trigger = { kind: "once", runAt: Math.floor(t.runAt) };
      }
    } else if (t.kind === "interval") {
      if (typeof t.everyMinutes !== "number" || !Number.isInteger(t.everyMinutes) || t.everyMinutes < MIN_INTERVAL_MINUTES || t.everyMinutes > MAX_INTERVAL_MINUTES) {
        errors.push({ path: "trigger.everyMinutes", message: `everyMinutes must be an integer between ${MIN_INTERVAL_MINUTES} and ${MAX_INTERVAL_MINUTES}` });
      } else {
        const anchorAt = typeof t.anchorAt === "number" && Number.isFinite(t.anchorAt) ? Math.floor(t.anchorAt) : undefined;
        trigger = anchorAt !== undefined ? { kind: "interval", everyMinutes: t.everyMinutes, anchorAt } : { kind: "interval", everyMinutes: t.everyMinutes };
      }
    } else if (t.kind === "daily") {
      if (typeof t.hour !== "number" || !Number.isInteger(t.hour) || t.hour < 0 || t.hour > 23) {
        errors.push({ path: "trigger.hour", message: "hour must be an integer 0-23" });
      }
      if (typeof t.minute !== "number" || !Number.isInteger(t.minute) || t.minute < 0 || t.minute > 59) {
        errors.push({ path: "trigger.minute", message: "minute must be an integer 0-59" });
      }
      if (t.weekdays !== undefined) {
        if (!Array.isArray(t.weekdays) || t.weekdays.some((d) => typeof d !== "number" || !Number.isInteger(d) || d < 0 || d > 6)) {
          errors.push({ path: "trigger.weekdays", message: "weekdays must be integers 0-6" });
        }
      }
      if (errors.length === 0) {
        const weekdays = normalizeWeekdays(t.weekdays as number[] | undefined);
        trigger = weekdays.length > 0 ? { kind: "daily", hour: t.hour as number, minute: t.minute as number, weekdays } : { kind: "daily", hour: t.hour as number, minute: t.minute as number };
      }
    } else if (t.kind === "cron") {
      const expr = typeof t.expr === "string" ? t.expr.trim() : "";
      const parsed = parseCron(expr);
      if (!parsed.ok) {
        errors.push({ path: "trigger.expr", message: parsed.error });
      } else {
        trigger = { kind: "cron", expr };
      }
    } else {
      errors.push({ path: "trigger.kind", message: "must be once, interval, daily, or cron" });
    }
  }

  if (errors.length > 0 || !trigger) return { ok: false, errors };
  return {
    ok: true,
    value: {
      ...(typeof id === "string" ? { id } : {}),
      actionId,
      enabled: enabled as boolean,
      trigger,
      catchUpMissed: catchUpMissed as boolean,
      notifyOnFailure: notifyOnFailure as boolean,
      ...(typeof input === "string" && input.length > 0 ? { input } : {}),
    },
  };
}
