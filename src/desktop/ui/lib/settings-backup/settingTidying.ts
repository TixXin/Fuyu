import type { BackupKey } from "./backup.ts";

export type TidySetting = (stored: unknown) => unknown;

const tidied = new Map<string, TidySetting>();

export function registerSettingTidying(key: BackupKey, tidy: TidySetting) {
  tidied.set(key, tidy);
}

export function settingTidying(key: BackupKey): TidySetting | null {
  return tidied.get(key) ?? null;
}
