import { BACKUP_KEYS, SETTINGS_SWITCH_PLUGINS, type BackupKey } from "./backup.ts";
import type { SettingsKeys } from "./settingsFile.ts";
import { settingTidying } from "./settingTidying.ts";

export type SettingChange = { key: BackupKey; before: string | null; after: string | null; tidied?: string[]; found?: boolean };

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

type Fields = Record<string, unknown>;

function sameField(left: Fields, right: Fields, field: string): boolean {
  return hasOwn(left, field) === hasOwn(right, field) && sameValue(left[field], right[field]);
}

function changedFields(previous: Fields, next: Fields): string[] {
  return [...new Set([...Object.keys(previous), ...Object.keys(next)])].filter((field) => !sameField(previous, next, field));
}

function mergeInto(current: Fields, previous: Fields, next: Fields, leftAlone: (field: string) => boolean): string {
  const merged: Fields = { ...current };
  for (const field of changedFields(previous, next)) {
    if (leftAlone(field)) continue;
    if (hasOwn(next, field)) merged[field] = next[field];
    else delete merged[field];
  }
  return JSON.stringify(merged);
}

export function mergeFields(currentRaw: string | null, previousRaw: string | null, nextRaw: string): string | null {
  const [current, previous, next] = [parseObject(currentRaw), parseObject(previousRaw), parseObject(nextRaw)];
  return current && previous && next ? mergeInto(current, previous, next, () => false) : null;
}

export function mergeChange(currentRaw: string | null, { before, after, tidied = [] }: SettingChange): string | null {
  if (after === null) return null;
  const [current, next] = [parseObject(currentRaw), parseObject(after)];
  const previous = before === null && tidied.length > 0 ? {} : parseObject(before);
  if (!current || !previous || !next) return after;
  return mergeInto(current, previous, next, (field) => tidied.includes(field) && !sameField(current, previous, field));
}

export function mergeLaterChange(committedRaw: string | null, { before, after }: SettingChange, localRaw: string): string | null {
  const [committed, previous, sent, local] = [parseObject(committedRaw), parseObject(before), parseObject(after), parseObject(localRaw)];
  if (!committed || !previous || !local) return null;
  return mergeInto(committed, previous, local, (field) => sent !== null && sameField(sent, local, field));
}

function tidiedFields(key: BackupKey, before: string | null, after: string | null, earlier: SettingChange | undefined): string[] {
  const tidy = settingTidying(key);
  const [previous, next] = [before === null ? {} : parseObject(before), parseObject(after)];
  if (!tidy || !previous || !next) return [];
  const written = parseObject(earlier?.after);
  const untouched = (field: string) => {
    if (!written || sameField(written, previous, field)) return true;
    return earlier?.tidied?.includes(field) === true && sameField(written, next, field);
  };
  const filled = changedFields(previous, next).filter((field) => hasOwn(next, field) && untouched(field));
  if (filled.length === 0) return [];
  const shown = parseObject(JSON.stringify(tidy(before === null ? undefined : previous)));
  return shown ? filled.filter((field) => sameField(shown, next, field)) : [];
}

export function settingChange(key: BackupKey, before: string | null, after: string | null, earlier?: SettingChange): SettingChange {
  const tidied = tidiedFields(key, before, after, earlier);
  return tidied.length > 0 ? { key, before, after, tidied } : { key, before, after };
}

export function unsavedChanges(local: SettingsKeys, file: SettingsKeys): SettingChange[] {
  return BACKUP_KEYS.flatMap((key) => {
    const [before, after] = [file[key] ?? null, local[key] ?? null];
    return sameSetting(key, before, after) ? [] : [{ key, before, after }];
  });
}
