import { isBuiltinTranslationProvider, isTranslationProvider } from "../../lib/ai-services/providers.ts";
import { readJson } from "../../lib/storage.ts";
import { compareVersions, parseVersion } from "./releaseHistory.ts";

export type SettingLostInOlderVersion = "screenshotHistory" | "titleOnly" | "presets" | "notFullscreen" | "pluginEngine";

export const PRESETS_KEPT_BY_OLDER_VERSIONS = 6;

const FIRST_TO_KNOW: Record<SettingLostInOlderVersion, string> = {
  screenshotHistory: "0.4.1-beta.1",
  titleOnly: "0.4.1-beta.1",
  presets: "0.4.1-beta.1",
  notFullscreen: "0.4.1-beta.3",
  pluginEngine: "0.4.1-beta.2",
};

const KEEPS_NEWER_VALUES = "0.3.18";
const REWRITES_NEWER_VALUES = "0.4.1-beta.2";

export function lostSettingsComeBack(targetVersion: string, restoresBackup: boolean): boolean {
  return !restoresBackup && !isOlder(targetVersion, KEEPS_NEWER_VALUES) && isOlder(targetVersion, REWRITES_NEWER_VALUES);
}

function isOlder(version: string, first: string) {
  const [parsed, known] = [parseVersion(version), parseVersion(first)];
  return parsed !== null && known !== null && compareVersions(parsed, known) < 0;
}

const record = (value: unknown) => (value && typeof value === "object" ? (value as Record<string, unknown>) : {});

export function settingsLostIn(targetVersion: string, read: (key: string) => unknown = readJson): SettingLostInOlderVersion[] {
  const push = record(read("fuyu-agent-push"));
  const presets = read("fuyu-setting-presets");
  const { notFullscreenApps } = record(read("fuyu-settings"));
  const { provider } = record(read("fuyu-translation-settings"));
  const inUse: Record<SettingLostInOlderVersion, boolean> = {
    screenshotHistory: record(read("fuyu-screenshot-settings")).historyDays === 0,
    titleOnly: push.enabled === true && push.channel === "ccConnect" && push.titleOnly === true,
    presets: Array.isArray(presets) && presets.length > PRESETS_KEPT_BY_OLDER_VERSIONS,
    notFullscreen: Array.isArray(notFullscreenApps) && notFullscreenApps.length > 0,
    pluginEngine: isTranslationProvider(provider) && !isBuiltinTranslationProvider(provider),
  };
  return (Object.keys(inUse) as SettingLostInOlderVersion[]).filter((setting) => inUse[setting] && isOlder(targetVersion, FIRST_TO_KNOW[setting]));
}
