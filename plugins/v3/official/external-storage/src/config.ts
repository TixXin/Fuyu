export type SortBy = "name" | "mtime" | "size";

export const SNOOZE_CHOICES = [3, 5, 10, 15] as const;
export const SORT_CHOICES: readonly SortBy[] = ["name", "mtime", "size"];
export const CONFIG_VERSION = 1;

export interface ExternalStorageConfig {
  version: number;
  promptOnInsert: boolean;
  snoozeMinutes: number;
  showHidden: boolean;
  sortBy: SortBy;
  confirmDelete: boolean;
  showOnBar: boolean;
}

export const DEFAULT_CONFIG: ExternalStorageConfig = {
  version: CONFIG_VERSION,
  promptOnInsert: true,
  snoozeMinutes: 5,
  showHidden: false,
  sortBy: "name",
  confirmDelete: true,
  showOnBar: false,
};

function flag(value: unknown, fallback: boolean): boolean {
  return typeof value === "boolean" ? value : fallback;
}

function pick<T extends string>(value: unknown, allowed: readonly T[], fallback: T): T {
  return allowed.includes(value as T) ? (value as T) : fallback;
}

function choice(value: unknown, allowed: readonly number[], fallback: number): number {
  const n = typeof value === "number" ? value : Number(value);
  return allowed.includes(n) ? n : fallback;
}

export function normalizeConfig(raw: unknown, base: ExternalStorageConfig = DEFAULT_CONFIG): ExternalStorageConfig {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return { ...base };
  const input = raw as Record<string, unknown>;
  return {
    version: CONFIG_VERSION,
    promptOnInsert: flag(input.promptOnInsert, base.promptOnInsert),
    snoozeMinutes: choice(input.snoozeMinutes, SNOOZE_CHOICES, base.snoozeMinutes),
    showHidden: flag(input.showHidden, base.showHidden),
    sortBy: pick(input.sortBy, SORT_CHOICES, base.sortBy),
    confirmDelete: flag(input.confirmDelete, base.confirmDelete),
    showOnBar: flag(input.showOnBar, base.showOnBar),
  };
}
