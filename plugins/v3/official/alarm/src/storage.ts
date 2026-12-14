import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { normalizeAlarms, normalizeSnoozed, sampleAlarms, type AlarmItem, type SnoozedAlarm } from "./model.ts";
import { settingsFromStored, type AlarmSettings } from "./settingsModel.ts";

export type StoredAlarms = {
  alarms: AlarmItem[];
  settings: AlarmSettings;
  snoozed: SnoozedAlarm | null;
  lastSeenAt: number | null;
  sample?: boolean;
};

export function readStored(file: string, zh: boolean): StoredAlarms {
  if (!existsSync(file)) {
    const settings = settingsFromStored(null);
    return {
      alarms: sampleAlarms(zh, settings.defaultTone),
      settings,
      snoozed: null,
      lastSeenAt: null,
      sample: true,
    };
  }
  let raw: Record<string, unknown> | null = null;
  try {
    const parsed = JSON.parse(readFileSync(file, "utf8")) as unknown;
    if (parsed && typeof parsed === "object") raw = parsed as Record<string, unknown>;
  } catch {
    raw = null;
  }
  const settings = settingsFromStored(raw);
  const alarms = normalizeAlarms(raw?.alarms, settings.defaultTone);
  return {
    alarms,
    settings,
    snoozed: normalizeSnoozed(raw?.snoozed),
    lastSeenAt: typeof raw?.lastSeenAt === "number" && Number.isFinite(raw.lastSeenAt) ? raw.lastSeenAt : null,
    ...(raw?.sample === true && alarms.length > 0 ? { sample: true } : {}),
  };
}

export function writeStored(dir: string, file: string, stored: StoredAlarms) {
  try {
    mkdirSync(dir, { recursive: true });
    writeFileSync(file, `${JSON.stringify(stored, null, 2)}\n`, "utf8");
  } catch {}
}
