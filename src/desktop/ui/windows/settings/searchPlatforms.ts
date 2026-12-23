import type { LocaleCode } from "../../i18n";
import { en as enGameMode, zhCN as zhGameMode } from "../../i18n/sections/settings/gameMode.ts";
import { en as enLayout, zhCN as zhLayout } from "../../i18n/sections/settings/layout.ts";
import { en as enPosition, zhCN as zhPosition } from "../../i18n/sections/settings/position.ts";
import type { SettingsCategory } from "./categories";

type Titles = Record<LocaleCode, string>;

const layout = (key: "launchAtStartup" | "launchAtStartupMac" | "trayIcon" | "trayIconMac" | "trayCard" | "trayCardMac"): Titles => ({ "zh-CN": zhLayout[key], en: enLayout[key] });

export const MAC_NAMES: readonly { page: SettingsCategory; from: Titles; to: Titles }[] = [
  { page: "general", from: layout("launchAtStartup"), to: layout("launchAtStartupMac") },
  { page: "general", from: layout("trayIcon"), to: layout("trayIconMac") },
  { page: "general", from: layout("trayCard"), to: layout("trayCardMac") },
  { page: "appearance", from: { "zh-CN": zhPosition.topBar, en: enPosition.topBar }, to: { "zh-CN": zhPosition.menuBar, en: enPosition.menuBar } },
];

export const WINDOWS_ONLY: readonly { page: SettingsCategory; title: string }[] = [
  { page: "messagesIm", title: "TIM" },
  ...[zhGameMode, enGameMode].flatMap(({ notFullscreen }) => [notFullscreen.running, notFullscreen.manual].map((title) => ({ page: "behaviorPower" as const, title }))),
];
