export type BarMetric = "next" | "water" | "sedentary";

export type SedentarySettings = {
  enabled: boolean;
  intervalMinutes: number;
  idleResetMinutes: number;
  snoozeMinutes: number;
};

export type WaterSettings = {
  enabled: boolean;
  intervalMinutes: number;
  dailyGoalCups: number;
  cupMl: number;
  snoozeMinutes: number;
  quietAfterGoal: boolean;
};

export type EyeCareSettings = {
  enabled: boolean;
  intervalMinutes: number;
  restSeconds: number;
  snoozeMinutes: number;
};

export type HealthSettings = {
  sedentary: SedentarySettings;
  water: WaterSettings;
  eyeCare: EyeCareSettings;
  pauseOnQuiet: boolean;
  sound: boolean;
  showInBar: boolean;
  barMetric: BarMetric;
};

export type HealthSettingsPatch = {
  sedentary?: Partial<SedentarySettings>;
  water?: Partial<WaterSettings>;
  eyeCare?: Partial<EyeCareSettings>;
  pauseOnQuiet?: boolean;
  sound?: boolean;
  showInBar?: boolean;
  barMetric?: BarMetric;
};

export const SEDENTARY_INTERVAL_CHOICES = [20, 30, 45, 60, 90, 120] as const;
export const IDLE_RESET_CHOICES = [2, 3, 5, 10, 15, 20] as const;
export const WATER_INTERVAL_CHOICES = [30, 45, 60, 90, 120] as const;
export const WATER_GOAL_CHOICES = [4, 6, 8, 10, 12] as const;
export const EYE_INTERVAL_CHOICES = [15, 20, 30, 45, 60] as const;
export const EYE_REST_CHOICES = [15, 20, 30, 60] as const;
export const SNOOZE_CHOICES = [5, 10, 15, 20, 30] as const;

export const DEFAULT_SETTINGS: HealthSettings = {
  sedentary: {
    enabled: true,
    intervalMinutes: 45,
    idleResetMinutes: 5,
    snoozeMinutes: 10,
  },
  water: {
    enabled: true,
    intervalMinutes: 60,
    dailyGoalCups: 8,
    cupMl: 250,
    snoozeMinutes: 10,
    quietAfterGoal: true,
  },
  eyeCare: {
    enabled: true,
    intervalMinutes: 20,
    restSeconds: 20,
    snoozeMinutes: 5,
  },
  pauseOnQuiet: true,
  sound: false,
  showInBar: false,
  barMetric: "next",
};

function clampInt(value: unknown, min: number, max: number, fallback: number): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return fallback;
  return Math.min(max, Math.max(min, Math.round(value)));
}

function asRecord(value: unknown): Record<string, unknown> | null {
  return value && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

function asBool(value: unknown, fallback: boolean): boolean {
  return typeof value === "boolean" ? value : fallback;
}

function asBarMetric(value: unknown, fallback: BarMetric): BarMetric {
  return value === "next" || value === "water" || value === "sedentary" ? value : fallback;
}

export function normalizeSettings(raw: unknown): HealthSettings {
  const root = asRecord(raw);
  const sed = asRecord(root?.sedentary);
  const wat = asRecord(root?.water);
  const eye = asRecord(root?.eyeCare);
  return {
    sedentary: {
      enabled: asBool(sed?.enabled, DEFAULT_SETTINGS.sedentary.enabled),
      intervalMinutes: clampInt(sed?.intervalMinutes, 10, 180, DEFAULT_SETTINGS.sedentary.intervalMinutes),
      idleResetMinutes: clampInt(sed?.idleResetMinutes, 1, 60, DEFAULT_SETTINGS.sedentary.idleResetMinutes),
      snoozeMinutes: clampInt(sed?.snoozeMinutes, 1, 60, DEFAULT_SETTINGS.sedentary.snoozeMinutes),
    },
    water: {
      enabled: asBool(wat?.enabled, DEFAULT_SETTINGS.water.enabled),
      intervalMinutes: clampInt(wat?.intervalMinutes, 15, 240, DEFAULT_SETTINGS.water.intervalMinutes),
      dailyGoalCups: clampInt(wat?.dailyGoalCups, 1, 20, DEFAULT_SETTINGS.water.dailyGoalCups),
      cupMl: clampInt(wat?.cupMl, 100, 600, DEFAULT_SETTINGS.water.cupMl),
      snoozeMinutes: clampInt(wat?.snoozeMinutes, 1, 60, DEFAULT_SETTINGS.water.snoozeMinutes),
      quietAfterGoal: asBool(wat?.quietAfterGoal, DEFAULT_SETTINGS.water.quietAfterGoal),
    },
    eyeCare: {
      enabled: asBool(eye?.enabled, DEFAULT_SETTINGS.eyeCare.enabled),
      intervalMinutes: clampInt(eye?.intervalMinutes, 5, 120, DEFAULT_SETTINGS.eyeCare.intervalMinutes),
      restSeconds: clampInt(eye?.restSeconds, 10, 300, DEFAULT_SETTINGS.eyeCare.restSeconds),
      snoozeMinutes: clampInt(eye?.snoozeMinutes, 1, 30, DEFAULT_SETTINGS.eyeCare.snoozeMinutes),
    },
    pauseOnQuiet: asBool(root?.pauseOnQuiet, DEFAULT_SETTINGS.pauseOnQuiet),
    sound: asBool(root?.sound, DEFAULT_SETTINGS.sound),
    showInBar: asBool(root?.showInBar, DEFAULT_SETTINGS.showInBar),
    barMetric: asBarMetric(root?.barMetric, DEFAULT_SETTINGS.barMetric),
  };
}

export function applySettingsPatch(current: HealthSettings, patch: HealthSettingsPatch | undefined): HealthSettings {
  if (!patch) return current;
  return normalizeSettings({
    ...current,
    ...patch,
    sedentary: { ...current.sedentary, ...(patch.sedentary ?? {}) },
    water: { ...current.water, ...(patch.water ?? {}) },
    eyeCare: { ...current.eyeCare, ...(patch.eyeCare ?? {}) },
  });
}
