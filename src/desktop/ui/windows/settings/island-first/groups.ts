import type { SettingsCategory } from "../../../features/plugin-kernel/settingsCategories.ts";

export const ISLAND_HOME: SettingsCategory = "islandLayout";

export const ISLAND_REGIONS = [
  { id: "bar", pages: ["islandLayout"] },
  { id: "panel", pages: ["islandPanel"] },
  { id: "display", pages: ["islandDisplay"] },
  { id: "look", pages: ["theme", "themeStyle"] },
  { id: "place", pages: ["appearance"] },
  { id: "motion", pages: ["behavior", "behaviorMotion", "behaviorTuck", "behaviorPower"] },
  { id: "wings", pages: ["sideDocks"] },
] as const satisfies readonly { id: string; pages: readonly SettingsCategory[] }[];

export type IslandRegion = (typeof ISLAND_REGIONS)[number]["id"];

export const FEATURE_CARDS = [
  { feature: "todos", pages: ["todos", "todosArchive"], alerts: "todosReminders" },
  { feature: "calendar", pages: ["calendar"], alerts: "calendarAlerts" },
  { feature: "music", pages: ["music", "musicLyrics", "musicLyricsStyle"] },
  { feature: "clipboard", pages: ["clipboard", "clipboardHistory", "clipboardSnippets"] },
  { feature: "screenshot", pages: ["screenshot", "screenshotRecord"] },
  { feature: "translation", pages: ["translation"] },
  { feature: "voiceInput", pages: ["voiceInput"] },
  { feature: "shelf", pages: ["shelf"] },
] as const satisfies readonly { feature: string; pages: readonly SettingsCategory[]; alerts?: SettingsCategory }[];

export type FeatureCard = (typeof FEATURE_CARDS)[number];
export type FeatureCardId = FeatureCard["feature"];

export const TOP_TABS = ["island", "features", "agents", "notify", "general", "plugins", "about"] as const;
export type TopTab = (typeof TOP_TABS)[number];
export type ListTab = Exclude<TopTab, "island" | "features">;

export const TAB_PAGES: Record<ListTab, readonly SettingsCategory[]> = {
  agents: ["aiServices", "agents", "agentConnect", "agentApprovals", "agentAppearance", "agentSessions", "agentRings", "agentRemote"],
  notify: ["noticeCenter", "messagesIm", "messages", "agentAlerts", "agentNoticeLook", "sounds", "agentPush", "todosReminders", "calendarAlerts", "timer", "timerAlerts", "behaviorAlerts"],
  general: ["overview", "changed", "general", "generalNetwork", "generalData", "generalSync", "shortcuts", "shortcutsIsland", "shortcutsReference"],
  plugins: ["pluginsV3", "pluginSettings", "pluginMarket", "pluginDiagnostics", "actions", "generalApi"],
  about: ["about", "aboutChangelog", "aboutPlugins", "aboutHelp", "aboutContributors"],
};

const LIST_TABS = Object.keys(TAB_PAGES) as ListTab[];

export function regionOf(page: SettingsCategory): IslandRegion | null {
  return ISLAND_REGIONS.find((region) => (region.pages as readonly SettingsCategory[]).includes(page))?.id ?? null;
}

export function regionPages(region: IslandRegion): readonly SettingsCategory[] {
  return ISLAND_REGIONS.find((item) => item.id === region)?.pages ?? [];
}

export function alertsOf(card: FeatureCard): SettingsCategory | null {
  return "alerts" in card ? card.alerts : null;
}

export function cardOf(page: SettingsCategory): FeatureCard | null {
  return FEATURE_CARDS.find((card) => (card.pages as readonly SettingsCategory[]).includes(page)) ?? null;
}

export function tabOf(page: SettingsCategory): TopTab {
  if (regionOf(page)) return "island";
  if (cardOf(page)) return "features";
  return LIST_TABS.find((tab) => TAB_PAGES[tab].includes(page)) ?? "general";
}

export function pagesOf(tab: TopTab): readonly SettingsCategory[] {
  if (tab === "island") return ISLAND_REGIONS.flatMap((region) => region.pages);
  if (tab === "features") return FEATURE_CARDS.flatMap((card) => card.pages);
  return TAB_PAGES[tab];
}
