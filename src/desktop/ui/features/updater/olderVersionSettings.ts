import { isBuiltinTranslationProvider, isTranslationProvider } from "../../lib/ai-services/providers.ts";
import { normalizeGameModeApps, waitsUntilFilled } from "../../lib/settings/gameModeApps.ts";
import { hasAppsToTuck } from "../../lib/settings/tuckMode.ts";
import { readJson } from "../../lib/storage.ts";
import { compareVersions, parseVersion } from "./releaseHistory.ts";

export type SettingLostInOlderVersion = "screenshotHistory" | "titleOnly" | "presets" | "notFullscreen" | "pluginEngine" | "tuckChoices";

export const PRESETS_KEPT_BY_OLDER_VERSIONS = 6;

const FIRST_TO_KNOW: Record<SettingLostInOlderVersion, string> = {
  screenshotHistory: "0.4.1-beta.1",
  titleOnly: "0.4.1-beta.1",
  presets: "0.4.1-beta.1",
  notFullscreen: "0.4.1-beta.3",
  pluginEngine: "0.4.1-beta.2",
  tuckChoices: "0.4.2-beta.1",
};

const KEEPS_NEWER_VALUES = "0.3.18";
const REWRITES_NEWER_VALUES = "0.4.1-beta.2";

export function lostSettingsComeBack(targetVersion: string, restoresBackup: boolean, lost: readonly SettingLostInOlderVersion[]): boolean {
  if (restoresBackup || isOlder(targetVersion, KEEPS_NEWER_VALUES)) return false;
  return isOlder(targetVersion, REWRITES_NEWER_VALUES) || lost.every((setting) => setting === "tuckChoices");
}

function isOlder(version: string, first: string) {
  const [parsed, known] = [parseVersion(version), parseVersion(first)];
  return parsed !== null && known !== null && compareVersions(parsed, known) < 0;
}

const record = (value: unknown) => (value && typeof value === "object" ? (value as Record<string, unknown>) : {});

export function settingsLostIn(targetVersion: string, read: (key: string) => unknown = readJson): SettingLostInOlderVersion[] {
  const push = record(read("fuyu-agent-push"));
  const presets = read("fuyu-setting-presets");
  const { notFullscreenApps, gameModeApps, appAutoTuck } = record(read("fuyu-settings"));
  const listed = normalizeGameModeApps(gameModeApps);
  const { provider } = record(read("fuyu-translation-settings"));
  const inUse: Record<SettingLostInOlderVersion, boolean> = {
    screenshotHistory: record(read("fuyu-screenshot-settings")).historyDays === 0,
    titleOnly: push.enabled === true && push.channel === "ccConnect" && push.titleOnly === true,
    presets: Array.isArray(presets) && presets.length > PRESETS_KEPT_BY_OLDER_VERSIONS,
    notFullscreen: Array.isArray(notFullscreenApps) && notFullscreenApps.length > 0,
    pluginEngine: isTranslationProvider(provider) && !isBuiltinTranslationProvider(provider),
    tuckChoices: listed.some(waitsUntilFilled) || (appAutoTuck === false && hasAppsToTuck(listed)),
  };
  return (Object.keys(inUse) as SettingLostInOlderVersion[]).filter((setting) => inUse[setting] && isOlder(targetVersion, FIRST_TO_KNOW[setting]));
}
