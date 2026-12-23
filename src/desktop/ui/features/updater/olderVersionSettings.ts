import { readJson } from "../../lib/storage.ts";
import { compareVersions, parseVersion } from "./releaseHistory.ts";

export type SettingLostInOlderVersion = "screenshotHistory" | "titleOnly" | "presets";

export const PRESETS_KEPT_BY_OLDER_VERSIONS = 6;

const KNOWS_THESE_SETTINGS = parseVersion("0.4.1-beta.1");

const KEEPS_NEWER_VALUES = parseVersion("0.3.18");

export function lostSettingsComeBack(targetVersion: string, restoresBackup: boolean): boolean {
  const target = parseVersion(targetVersion);
  return !restoresBackup && target !== null && KEEPS_NEWER_VALUES !== null && compareVersions(target, KEEPS_NEWER_VALUES) >= 0;
}

const record = (value: unknown) => (value && typeof value === "object" ? (value as Record<string, unknown>) : {});

export function settingsLostIn(targetVersion: string, read: (key: string) => unknown = readJson): SettingLostInOlderVersion[] {
  const target = parseVersion(targetVersion);
  if (!target || !KNOWS_THESE_SETTINGS || compareVersions(target, KNOWS_THESE_SETTINGS) >= 0) return [];
  const push = record(read("fuyu-agent-push"));
  const presets = read("fuyu-setting-presets");
  const inUse: Record<SettingLostInOlderVersion, boolean> = {
    screenshotHistory: record(read("fuyu-screenshot-settings")).historyDays === 0,
    titleOnly: push.enabled === true && push.channel === "ccConnect" && push.titleOnly === true,
    presets: Array.isArray(presets) && presets.length > PRESETS_KEPT_BY_OLDER_VERSIONS,
  };
  return (Object.keys(inUse) as SettingLostInOlderVersion[]).filter((setting) => inUse[setting]);
}
