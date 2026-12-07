import { DEFAULT_SETTINGS, type HealthSettings } from "./settingsModel.ts";

export {
  DEFAULT_SETTINGS,
  EYE_INTERVAL_CHOICES,
  EYE_REST_CHOICES,
  IDLE_RESET_CHOICES,
  SEDENTARY_INTERVAL_CHOICES,
  SNOOZE_CHOICES,
  WATER_GOAL_CHOICES,
  WATER_INTERVAL_CHOICES,
  applySettingsPatch,
  normalizeSettings,
  type BarMetric,
  type EyeCareSettings,
  type HealthSettings,
  type HealthSettingsPatch,
  type SedentarySettings,
  type WaterSettings,
} from "./settingsModel.ts";

export type ReminderKind = "sedentary" | "water" | "eyeCare";
export type PauseReason = "manual" | "quiet" | "away" | "locked" | null;

export type TrackerSlot = {
  elapsedMs: number;
  dueAt: number | null;
  snoozedUntil: number | null;
  notifiedAt: number | null;
};

export type WaterSlot = TrackerSlot & {
  cupsToday: number;
};

export type EyeCareSlot = TrackerSlot & {
  restingUntil: number | null;
};

export type HealthState = {
  date: string;
  sedentary: TrackerSlot;
  water: WaterSlot;
  eyeCare: EyeCareSlot;
  standsToday: number;
  eyeRestsToday: number;
  manualPaused: boolean;
  quiet: boolean;
  locked: boolean;
  away: boolean;
  lastTickAt: number;
};

export type HealthSnapshot = {
  at: number;
  settings: HealthSettings;
  state: HealthState;
  idleAvailable: boolean | null;
};

export type AdvanceContext = {
  quiet?: boolean;
  idleSeconds?: number | null;
  locked?: boolean | null;
  sleptMs?: number;
};

export type AdvanceResult = {
  state: HealthState;
  triggered: ReminderKind[];
  resetByAway: boolean;
};

export const METHODS = {
  snapshot: "snapshot",
  setSettings: "setSettings",
  stand: "stand",
  logWater: "logWater",
  startEyeRest: "startEyeRest",
  completeEyeRest: "completeEyeRest",
  snooze: "snooze",
  setPaused: "setPaused",
  reportQuiet: "reportQuiet",
} as const;

export const TOPICS = {
  snapshot: "snapshot",
  chime: "chime",
} as const;

const MAX_STEP_MS = 120_000;

export function dateKey(at = Date.now()): string {
  const d = new Date(at);
  const year = d.getFullYear();
  const month = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

export function emptySlot(): TrackerSlot {
  return { elapsedMs: 0, dueAt: null, snoozedUntil: null, notifiedAt: null };
}

export function createInitialState(at = Date.now()): HealthState {
  return {
    date: dateKey(at),
    sedentary: emptySlot(),
    water: { ...emptySlot(), cupsToday: 0 },
    eyeCare: { ...emptySlot(), restingUntil: null },
    standsToday: 0,
    eyeRestsToday: 0,
    manualPaused: false,
    quiet: false,
    locked: false,
    away: false,
    lastTickAt: at,
  };
}

export const EMPTY_SNAPSHOT: HealthSnapshot = {
  at: 0,
  settings: DEFAULT_SETTINGS,
  state: createInitialState(0),
  idleAvailable: null,
};

export function rollDay(state: HealthState, now: number): HealthState {
  const today = dateKey(now);
  if (state.date === today) return state;
  return {
    ...state,
    date: today,
    sedentary: emptySlot(),
    water: { ...emptySlot(), cupsToday: 0 },
    eyeCare: { ...emptySlot(), restingUntil: null },
    standsToday: 0,
    eyeRestsToday: 0,
    lastTickAt: now,
  };
}

export function isWaterGoalMet(state: HealthState, settings: HealthSettings): boolean {
  return settings.water.dailyGoalCups > 0 && state.water.cupsToday >= settings.water.dailyGoalCups;
}

export function pauseReasonOf(state: HealthState, settings: HealthSettings): PauseReason {
  if (state.manualPaused) return "manual";
  if (state.locked) return "locked";
  if (state.away) return "away";
  if (settings.pauseOnQuiet && state.quiet) return "quiet";
  return null;
}

function advanceSlot(
  slot: TrackerSlot,
  enabled: boolean,
  intervalMs: number,
  dt: number,
  now: number,
): { slot: TrackerSlot; triggered: boolean } {
  if (!enabled) {
    return { slot: emptySlot(), triggered: false };
  }
  if (slot.snoozedUntil !== null) {
    if (now >= slot.snoozedUntil) {
      return {
        slot: { elapsedMs: intervalMs, dueAt: now, snoozedUntil: null, notifiedAt: now },
        triggered: true,
      };
    }
    return { slot, triggered: false };
  }
  if (slot.dueAt !== null) {
    if (slot.notifiedAt === null) {
      return { slot: { ...slot, notifiedAt: now }, triggered: true };
    }
    return { slot, triggered: false };
  }
  const elapsedMs = Math.min(intervalMs, slot.elapsedMs + dt);
  if (elapsedMs >= intervalMs) {
    return {
      slot: { elapsedMs: intervalMs, dueAt: now, snoozedUntil: null, notifiedAt: now },
      triggered: true,
    };
  }
  return { slot: { ...slot, elapsedMs }, triggered: false };
}

export function advanceHealth(
  input: HealthState,
  settings: HealthSettings,
  now: number,
  context: AdvanceContext = {},
): AdvanceResult {
  const rolled = rollDay(input, now);
  const quiet = typeof context.quiet === "boolean" ? context.quiet : rolled.quiet;
  const locked = typeof context.locked === "boolean" ? context.locked : rolled.locked;
  const idleLimitSec = settings.sedentary.idleResetMinutes * 60;
  const idleAway = typeof context.idleSeconds === "number" && Number.isFinite(context.idleSeconds) && context.idleSeconds >= idleLimitSec;
  const sleepAway = typeof context.sleptMs === "number" && Number.isFinite(context.sleptMs) && context.sleptMs >= idleLimitSec * 1000;
  const away = locked || idleAway || sleepAway;

  if (away) {
    const hadProgress =
      rolled.sedentary.elapsedMs > 0 ||
      rolled.sedentary.dueAt !== null ||
      rolled.sedentary.snoozedUntil !== null ||
      rolled.eyeCare.elapsedMs > 0 ||
      rolled.eyeCare.dueAt !== null;
    return {
      state: {
        ...rolled,
        sedentary: emptySlot(),
        eyeCare: { ...emptySlot(), restingUntil: null },
        quiet,
        locked,
        away: true,
        lastTickAt: now,
      },
      triggered: [],
      resetByAway: !rolled.away && hadProgress,
    };
  }

  let eyeCare = rolled.eyeCare;
  let eyeRestsToday = rolled.eyeRestsToday;
  if (eyeCare.restingUntil !== null && now >= eyeCare.restingUntil) {
    eyeCare = { ...emptySlot(), restingUntil: null };
    eyeRestsToday += 1;
  }

  if (rolled.manualPaused || (settings.pauseOnQuiet && quiet)) {
    return {
      state: {
        ...rolled,
        eyeCare,
        eyeRestsToday,
        quiet,
        locked: false,
        away: false,
        lastTickAt: now,
      },
      triggered: [],
      resetByAway: false,
    };
  }

  const dt = Math.max(0, Math.min(now - rolled.lastTickAt, MAX_STEP_MS));
  const triggered: ReminderKind[] = [];

  const sedRes = advanceSlot(rolled.sedentary, settings.sedentary.enabled, settings.sedentary.intervalMinutes * 60_000, dt, now);
  if (sedRes.triggered) triggered.push("sedentary");

  const waterMuted = settings.water.quietAfterGoal && isWaterGoalMet(rolled, settings);
  const waterBase: TrackerSlot = waterMuted
    ? emptySlot()
    : {
        elapsedMs: rolled.water.elapsedMs,
        dueAt: rolled.water.dueAt,
        snoozedUntil: rolled.water.snoozedUntil,
        notifiedAt: rolled.water.notifiedAt,
      };
  const waterRes = advanceSlot(waterBase, settings.water.enabled && !waterMuted, settings.water.intervalMinutes * 60_000, dt, now);
  if (waterRes.triggered) triggered.push("water");

  let nextEyeCare = eyeCare;
  if (eyeCare.restingUntil === null) {
    const eyeRes = advanceSlot(eyeCare, settings.eyeCare.enabled, settings.eyeCare.intervalMinutes * 60_000, dt, now);
    nextEyeCare = { ...eyeRes.slot, restingUntil: null };
    if (eyeRes.triggered) triggered.push("eyeCare");
  }

  return {
    state: {
      ...rolled,
      sedentary: sedRes.slot,
      water: { ...waterRes.slot, cupsToday: rolled.water.cupsToday },
      eyeCare: nextEyeCare,
      eyeRestsToday,
      quiet,
      locked: false,
      away: false,
      lastTickAt: now,
    },
    triggered,
    resetByAway: false,
  };
}

export function markStoodUp(input: HealthState, now = Date.now()): HealthState {
  const rolled = rollDay(input, now);
  return {
    ...rolled,
    sedentary: emptySlot(),
    standsToday: rolled.standsToday + 1,
    lastTickAt: now,
  };
}

export function logWaterCup(input: HealthState, settings: HealthSettings, delta = 1, now = Date.now()): HealthState {
  const rolled = rollDay(input, now);
  const step = Number.isFinite(delta) ? Math.trunc(delta) : 1;
  const cupsToday = Math.max(0, Math.min(99, rolled.water.cupsToday + step));
  const resetTimer = step > 0 || (settings.water.quietAfterGoal && cupsToday >= settings.water.dailyGoalCups);
  return {
    ...rolled,
    water: resetTimer ? { ...emptySlot(), cupsToday } : { ...rolled.water, cupsToday },
    lastTickAt: now,
  };
}

export function startEyeRest(input: HealthState, settings: HealthSettings, now = Date.now()): HealthState {
  const rolled = rollDay(input, now);
  return {
    ...rolled,
    eyeCare: {
      ...emptySlot(),
      restingUntil: now + settings.eyeCare.restSeconds * 1000,
    },
    lastTickAt: now,
  };
}

export function completeEyeRest(input: HealthState, now = Date.now()): HealthState {
  const rolled = rollDay(input, now);
  return {
    ...rolled,
    eyeCare: { ...emptySlot(), restingUntil: null },
    eyeRestsToday: rolled.eyeRestsToday + 1,
    lastTickAt: now,
  };
}

export function snoozeReminder(input: HealthState, settings: HealthSettings, kind: ReminderKind, now = Date.now()): HealthState {
  const rolled = rollDay(input, now);
  if (kind === "sedentary") {
    return {
      ...rolled,
      sedentary: {
        elapsedMs: settings.sedentary.intervalMinutes * 60_000,
        dueAt: null,
        snoozedUntil: now + settings.sedentary.snoozeMinutes * 60_000,
        notifiedAt: null,
      },
      lastTickAt: now,
    };
  }
  if (kind === "water") {
    return {
      ...rolled,
      water: {
        ...rolled.water,
        elapsedMs: settings.water.intervalMinutes * 60_000,
        dueAt: null,
        snoozedUntil: now + settings.water.snoozeMinutes * 60_000,
        notifiedAt: null,
      },
      lastTickAt: now,
    };
  }
  return {
    ...rolled,
    eyeCare: {
      elapsedMs: settings.eyeCare.intervalMinutes * 60_000,
      dueAt: null,
      snoozedUntil: now + settings.eyeCare.snoozeMinutes * 60_000,
      notifiedAt: null,
      restingUntil: null,
    },
    lastTickAt: now,
  };
}

export function setManualPaused(input: HealthState, paused: boolean, now = Date.now()): HealthState {
  const rolled = rollDay(input, now);
  return { ...rolled, manualPaused: paused, lastTickAt: now };
}

export { activeDueKinds, formatCountdown, nextUpcoming, remainingForKind } from "./display.ts";
