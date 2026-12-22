import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { normalizeAlarms, normalizeSnoozes, sampleAlarms, type AlarmItem, type SnoozedAlarm } from "./model.ts";
import { settingsFromStored, type AlarmSettings } from "./settingsModel.ts";

export type StoredAlarms = {
  alarms: AlarmItem[];
  settings: AlarmSettings;
  snoozes: SnoozedAlarm[];
  lastSeenAt: number | null;
  sample?: boolean;
};

export function readStored(file: string, zh: boolean): StoredAlarms {
  if (!existsSync(file)) {
    const settings = settingsFromStored(null);
    return {
      alarms: sampleAlarms(zh, settings.defaultTone),
      settings,
      snoozes: [],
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
    snoozes: normalizeSnoozes(raw?.snoozes, raw?.snoozed),
    lastSeenAt: typeof raw?.lastSeenAt === "number" && Number.isFinite(raw.lastSeenAt) ? raw.lastSeenAt : null,
    ...(raw?.sample === true && alarms.length > 0 ? { sample: true } : {}),
  };
}

let writeSeq = 0;

export function writeStored(dir: string, file: string, stored: StoredAlarms) {
  mkdirSync(dir, { recursive: true });
  const temp = `${file}.${Date.now()}.${++writeSeq}.tmp`;
  try {
    writeFileSync(temp, `${JSON.stringify({ ...stored, snoozed: stored.snoozes[0] ?? null }, null, 2)}\n`, "utf8");
    renameSync(temp, file);
  } catch (error) {
    try {
      rmSync(temp, { force: true });
    } catch {
      void 0;
    }
    throw error;
  }
}
