import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { openOwnFile, storedObject, type LoadedFile } from "../../../../../packages/own-data-file/src/index.mjs";
import { currentLocale } from "./locale.ts";
import { normalizeAlarms, normalizeSnoozes, sampleAlarms, type AlarmItem, type SnoozedAlarm } from "./model.ts";
import { settingsFromStored, type AlarmSettings } from "./settingsModel.ts";

export type StoredAlarms = {
  alarms: AlarmItem[];
  settings: AlarmSettings;
  snoozes: SnoozedAlarm[];
  lastSeenAt: number | null;
  sample?: boolean;
};

function firstAlarms(zh: boolean): StoredAlarms {
  const settings = settingsFromStored(null);
  return { alarms: sampleAlarms(zh, settings.defaultTone), settings, snoozes: [], lastSeenAt: null, sample: true };
}

export function alarmsFrom(raw: Record<string, unknown> | null): StoredAlarms {
  const settings = settingsFromStored(raw);
  const alarms = normalizeAlarms(raw?.alarms, settings.defaultTone);
  return {
    alarms,
    settings,
    snoozes: normalizeSnoozes(raw?.snoozes, raw?.snoozed),
    lastSeenAt: typeof raw?.lastSeenAt === "number" && Number.isFinite(raw.lastSeenAt) ? raw.lastSeenAt : null,
    ...(raw?.sample === true && alarms.length > 0 ? { sample: true } : {}),
  };
}

export function openAlarms(ctx: Context, back: (stored: StoredAlarms) => void) {
  const storedOf = ({ value, fresh }: LoadedFile<StoredAlarms>) => value ?? (fresh ? firstAlarms(currentLocale() === "zh-CN") : alarmsFrom(null));
  const file = openOwnFile<StoredAlarms>(join(ctx.dataDir, "alarms.json"), {
    parse: (raw) => alarmsFrom(storedObject(raw, "alarms")),
    locale: currentLocale,
    every: (run, ms) => ctx.setInterval(run, ms),
    back: (loaded) => back(storedOf(loaded)),
  });
  return {
    stored: storedOf(file.load()),
    edit: file.editing(ctx.clients),
    save: (stored: StoredAlarms, light = false) => (light ? file.saveLight : file.save)({ ...stored, snoozed: stored.snoozes[0] ?? null }),
  };
}

export function mergeRung(before: StoredAlarms, next: StoredAlarms): AlarmItem[] {
  const rung = new Map(before.alarms.map((alarm) => [alarm.id, alarm.lastFiredMinute]));
  const snoozes = rung.size > 0 ? before.snoozes : next.snoozes;
  Object.assign(before, { sample: undefined }, next, { snoozes });
  return before.alarms.filter((alarm) => {
    const at = rung.get(alarm.id);
    if (!at || at <= (alarm.lastFiredMinute ?? "")) return false;
    alarm.lastFiredMinute = at;
    return true;
  });
}
