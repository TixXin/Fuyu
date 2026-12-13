import { BACKUP_KEYS, SETTINGS_SWITCH_PLUGINS, type BackupKey } from "./backup.ts";
import type { SettingsKeys } from "./settingsFile.ts";

export type SettingChange = { key: BackupKey; before: string | null; after: string | null };

const SWITCH_ONLY_KEYS: readonly BackupKey[] = ["fuyu-qq-notifications-enabled", "fuyu-wechat-reminders-enabled"];
const SWITCH_FIELDS: Partial<Record<BackupKey, readonly string[]>> = {
  "fuyu-settings": [...Object.keys(SETTINGS_SWITCH_PLUGINS), "mailEnabled"],
  "fuyu-voice-input": ["enabled"],
};

function parse(text: string | null | undefined): unknown {
  if (typeof text !== "string") return undefined;
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return undefined;
  }
}

function parseObject(text: string | null | undefined): Record<string, unknown> | null {
  const value = parse(text);
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

function hasOwn(object: Record<string, unknown>, field: string): boolean {
  return Object.prototype.hasOwnProperty.call(object, field);
}

function sameValue(left: unknown, right: unknown): boolean {
  if (left === right) return true;
  if (typeof left !== "object" || typeof right !== "object" || left === null || right === null) return false;
  if (Array.isArray(left) !== Array.isArray(right)) return false;
  const a = left as Record<string, unknown>;
  const b = right as Record<string, unknown>;
  const fields = Object.keys(a);
  return fields.length === Object.keys(b).length && fields.every((field) => hasOwn(b, field) && sameValue(a[field], b[field]));
}

export function sameSetting(key: BackupKey, left: string | null, right: string | null): boolean {
  if (left === right || SWITCH_ONLY_KEYS.includes(key)) return true;
  if (left === null || right === null) return false;
  const [a, b] = [parse(left), parse(right)];
  if (a === undefined || b === undefined) return false;
  const switches = SWITCH_FIELDS[key];
  const [x, y] = [parseObject(left), parseObject(right)];
  if (!switches || !x || !y) return sameValue(a, b);
  const rest = (object: Record<string, unknown>) => Object.fromEntries(Object.entries(object).filter(([field]) => !switches.includes(field)));
  return sameValue(rest(x), rest(y));
}

export function mergeFields(currentRaw: string | null, previousRaw: string | null, nextRaw: string): string | null {
  const [current, previous, next] = [parseObject(currentRaw), parseObject(previousRaw), parseObject(nextRaw)];
  if (!current || !previous || !next) return null;
  const merged: Record<string, unknown> = { ...current };
  for (const field of new Set([...Object.keys(previous), ...Object.keys(next)])) {
    const [before, after] = [hasOwn(previous, field), hasOwn(next, field)];
    if (before && after && sameValue(previous[field], next[field])) continue;
    if (after) merged[field] = next[field];
    else delete merged[field];
  }
  return JSON.stringify(merged);
}

export function unsavedChanges(local: SettingsKeys, file: SettingsKeys): SettingChange[] {
  return BACKUP_KEYS.flatMap((key) => {
    const [before, after] = [file[key] ?? null, local[key] ?? null];
    return sameSetting(key, before, after) ? [] : [{ key, before, after }];
  });
}
