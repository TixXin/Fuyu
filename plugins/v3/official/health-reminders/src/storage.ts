import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import {
  DEFAULT_SETTINGS,
  createInitialState,
  emptySlot,
  normalizeSettings,
  rollDay,
  type EyeCareSlot,
  type HealthSettings,
  type HealthState,
  type TrackerSlot,
  type WaterSlot,
} from "./model.ts";

function readJson(file: string): unknown {
  if (!existsSync(file)) return null;
  try {
    return JSON.parse(readFileSync(file, "utf8")) as unknown;
  } catch {
    return null;
  }
}

let writeSeq = 0;

function writeJsonStrict(file: string, data: unknown): void {
  mkdirSync(dirname(file), { recursive: true });
  const temp = `${file}.${Date.now()}.${++writeSeq}.tmp`;
  try {
    writeFileSync(temp, `${JSON.stringify(data, null, 2)}\n`, "utf8");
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

function writeJsonQuietly(file: string, data: unknown): void {
  try {
    writeJsonStrict(file, data);
  } catch {
    void 0;
  }
}

function numOrNull(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function nonNegInt(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) && value >= 0 ? Math.floor(value) : 0;
}

function normalizeSlot(raw: unknown): TrackerSlot {
  if (!raw || typeof raw !== "object") return emptySlot();
  const obj = raw as Record<string, unknown>;
  return {
    elapsedMs: nonNegInt(obj.elapsedMs),
    dueAt: numOrNull(obj.dueAt),
    snoozedUntil: numOrNull(obj.snoozedUntil),
    notifiedAt: numOrNull(obj.notifiedAt),
  };
}

export function readSettings(file: string): HealthSettings {
  return normalizeSettings(readJson(file));
}

export function writeSettings(file: string, settings: HealthSettings): void {
  writeJsonStrict(file, settings);
}

export function readState(file: string, now = Date.now(), idleResetMinutes = DEFAULT_SETTINGS.sedentary.idleResetMinutes): HealthState {
  const raw = readJson(file);
  if (!raw || typeof raw !== "object") return createInitialState(now);
  const obj = raw as Record<string, unknown>;
  const base = createInitialState(now);
  const waterObj = obj.water && typeof obj.water === "object" ? (obj.water as Record<string, unknown>) : null;
  const eyeObj = obj.eyeCare && typeof obj.eyeCare === "object" ? (obj.eyeCare as Record<string, unknown>) : null;
  const water: WaterSlot = {
    ...normalizeSlot(waterObj),
    cupsToday: nonNegInt(waterObj?.cupsToday),
  };
  const eyeCare: EyeCareSlot = {
    ...normalizeSlot(eyeObj),
    restingUntil: numOrNull(eyeObj?.restingUntil),
  };
  const stoppedAt = numOrNull(obj.lastTickAt);
  const rested = stoppedAt !== null && now - stoppedAt >= idleResetMinutes * 60_000;
  const loaded: HealthState = {
    date: typeof obj.date === "string" && obj.date.length > 0 ? obj.date : base.date,
    sedentary: rested ? base.sedentary : normalizeSlot(obj.sedentary),
    water,
    eyeCare: rested ? base.eyeCare : eyeCare,
    standsToday: nonNegInt(obj.standsToday),
    eyeRestsToday: nonNegInt(obj.eyeRestsToday),
    manualPaused: obj.manualPaused === true,
    quiet: false,
    locked: false,
    away: false,
    lastTickAt: now,
  };
  return rollDay(loaded, now);
}

export function writeState(file: string, state: HealthState): void {
  writeJsonQuietly(file, state);
}
