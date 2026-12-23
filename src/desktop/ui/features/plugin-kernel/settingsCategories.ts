import type { ComponentType } from "react";
import { Bell, Blocks, Bot, BrainCircuit, Cable, CalendarDays, Clapperboard, ClipboardList, Compass, Crop, FolderSync, Gauge, Inbox, Info, Keyboard, Languages, LayoutDashboard, LayoutTemplate, ListRestart, ListTodo, MemoryStick, MessageCircle, MessagesSquare, Mic, MousePointerClick, Music, Network, Palette, PanelRight, Plug, Server, ShieldCheck, SlidersHorizontal, Sparkles, Store, Timer, Users, Volume2, Workflow } from "lucide-react";
import type { PlatformFeature } from "../../lib/platform.ts";
import { defineSlot, type SettingsCategoryMeta } from "./slots.ts";

export type SettingsGroup = "basics" | "features" | "agents" | "extensions";

export interface CategoryContext {
  unsupported: ReadonlySet<PlatformFeature>;
  mac: boolean;
}

type BuiltinCategory = SettingsCategoryMeta<CategoryContext, SettingsGroup> & { id: string };

const supports = (feature: PlatformFeature) => ({ unsupported }: CategoryContext) => !unsupported.has(feature);

export const BUILTIN_CATEGORIES = [
  { id: "overview", icon: Compass, group: null },
  { id: "changed", icon: ListRestart, parent: "overview" },
  { id: "general", icon: SlidersHorizontal, group: "basics", tabs: ["general", "generalNetwork", "generalData", "generalSync", "generalApi"] },
  { id: "generalNetwork", icon: Network },
  { id: "generalData", icon: SlidersHorizontal },
  { id: "generalSync", icon: FolderSync, plugin: "sync", aliases: ["sync"] },
  { id: "generalApi", icon: Cable },
  { id: "islandLayout", icon: LayoutDashboard, group: "basics", tabs: ["theme", "themeStyle", "islandLayout", "islandPanel", "appearance", "islandDisplay", "behavior", "behaviorMotion", "behaviorTuck", "behaviorPower", "sideDocks"], aliases: ["appearanceCollapsed"] },
  { id: "theme", icon: Palette, aliases: ["themePresets", "themeMarket"] },
  { id: "themeStyle", icon: Sparkles, tabOf: "theme", aliases: ["themeGlass"] },
  { id: "islandPanel", icon: LayoutDashboard, tabOf: "islandLayout" },
  { id: "appearance", icon: LayoutTemplate },
  { id: "islandDisplay", icon: LayoutDashboard, tabOf: "appearance" },
  { id: "behavior", icon: MousePointerClick },
  { id: "behaviorMotion", icon: Clapperboard, tabOf: "behavior" },
  { id: "behaviorTuck", icon: MousePointerClick, tabOf: "behavior" },
  { id: "behaviorPower", icon: MousePointerClick, tabOf: "behavior", aliases: ["behaviorQuiet"] },
  { id: "sideDocks", icon: PanelRight },
  { id: "noticeCenter", icon: Bell, group: "basics", tabs: ["noticeCenter", "agentNoticeLook", "sounds", "agentPush"] },
  { id: "agentNoticeLook", icon: Bell, feature: "agents" },
  { id: "sounds", icon: Volume2, feature: "agents" },
  { id: "agentPush", icon: Bell, feature: "agents" },
  { id: "agentAlerts", icon: Bot, parent: "noticeCenter", feature: "agents" },
  { id: "messages", icon: MessageCircle, parent: "noticeCenter" },
  { id: "todosReminders", icon: ListTodo, parent: "noticeCenter", feature: "todos" },
  { id: "calendarAlerts", icon: CalendarDays, parent: "noticeCenter", feature: "calendar" },
  { id: "timerAlerts", icon: Timer, parent: "noticeCenter", aliases: ["timerBreaks"] },
  { id: "behaviorAlerts", icon: Volume2, parent: "noticeCenter" },
  { id: "shortcuts", icon: Keyboard, group: "basics", tabs: ["shortcuts", "shortcutsIsland", "shortcutsReference"] },
  { id: "shortcutsIsland", icon: Keyboard },
  { id: "shortcutsReference", icon: Keyboard },
  { id: "todos", icon: ListTodo, group: "features", tabs: ["todos", "todosArchive"], feature: "todos" },
  { id: "todosArchive", icon: ListTodo, feature: "todos", aliases: ["todosStorage"] },
  { id: "calendar", icon: CalendarDays, group: "features", feature: "calendar", aliases: ["calendarSources"] },
  { id: "messagesIm", icon: MessageCircle, group: "features", aliases: ["qq", "wechat", "mail", "messagesMail"] },
  { id: "timer", icon: Timer, group: "features" },
  { id: "music", icon: Music, group: "features", tabs: ["music", "musicLyrics", "musicLyricsStyle"], feature: "music", available: supports("music") },
  { id: "musicLyrics", icon: Music, feature: "music", available: supports("music") },
  { id: "musicLyricsStyle", icon: Music, feature: "music", available: supports("music") },
  { id: "clipboard", icon: ClipboardList, group: "features", tabs: ["clipboard", "clipboardHistory", "clipboardSnippets"], feature: "clipboard", available: supports("clipboard") },
  { id: "clipboardHistory", icon: ClipboardList, aliases: ["clipboardData", "clipboardLinks"], feature: "clipboard", available: supports("clipboard") },
  { id: "clipboardSnippets", icon: ClipboardList, feature: "clipboard", available: supports("clipboard") },
  { id: "screenshot", icon: Crop, group: "features", tabs: ["screenshot", "screenshotRecord"], feature: "screenshot", available: supports("screenshot"), aliases: ["screenshotHistory"] },
  { id: "screenshotRecord", icon: Crop, feature: "screenshot", available: supports("screenshot") },
  { id: "translation", icon: Languages, group: "features", tabs: ["translation", "voiceInput"], feature: "translation", available: supports("translation") },
  { id: "voiceInput", icon: Mic, feature: "voiceInput" },
  { id: "shelf", icon: Inbox, group: "features", feature: "shelf" },
  { id: "aiServices", icon: BrainCircuit, group: "extensions" },
  { id: "agents", icon: Bot, group: "extensions", tabs: ["agents", "agentConnect", "agentApprovals", "agentAppearance", "agentSessions", "agentRings", "agentRemote"], aliases: ["agentProviders"], feature: "agents" },
  { id: "agentConnect", icon: Plug, tabOf: "agents", feature: "agents", available: supports("agentConnect") },
  { id: "agentApprovals", icon: ShieldCheck, tabOf: "agents", feature: "agents" },
  { id: "agentAppearance", icon: Palette, feature: "agents" },
  { id: "agentSessions", icon: MessagesSquare, tabOf: "agentAppearance", feature: "agents" },
  { id: "agentRings", icon: Gauge, tabOf: "agentAppearance", feature: "agents" },
  { id: "agentRemote", icon: Server, aliases: ["agentTunnel"], feature: "agents", available: supports("agentRemote") },
  { id: "pluginsV3", icon: Blocks, group: "extensions", tabs: ["pluginsV3", "pluginSettings", "pluginMarket", "actions", "pluginDiagnostics"] },
  { id: "pluginSettings", icon: SlidersHorizontal },
  { id: "pluginMarket", icon: Store },
  { id: "actions", icon: Workflow },
  { id: "pluginDiagnostics", icon: MemoryStick },
  { id: "about", icon: Info, group: null, tabs: ["about", "aboutChangelog", "aboutPlugins", "aboutHelp", "aboutContributors"], aliases: ["updates"] },
  { id: "aboutChangelog", icon: Info, aliases: ["aboutHistory"] },
  { id: "aboutPlugins", icon: Blocks },
  { id: "aboutHelp", icon: Info },
  { id: "aboutContributors", icon: Users },
] as const satisfies readonly BuiltinCategory[];

type Builtin = (typeof BUILTIN_CATEGORIES)[number];
type WithTabs = Extract<Builtin, { tabs: readonly string[] }>;

export type SettingsCategory = Builtin["id"];
export type SettingsLink = SettingsCategory | "themeMarket";
export type SettingsEntry = WithTabs["id"];
export type TabbedCategory = WithTabs["tabs"][number];
export type TabLead = Extract<Builtin, { tabOf: string }>["tabOf"];
export type SettingsFeature = Extract<Builtin, { feature: string }>["feature"];

export type CategoryMeta = SettingsCategoryMeta<CategoryContext, SettingsGroup, SettingsCategory>;

export function settingsCategoryIcon(id: SettingsCategory) {
  return BUILTIN_CATEGORIES.find((category) => category.id === id)?.icon ?? Compass;
}

export function addSettingsCategory<Props extends object>(id: SettingsCategory, component: ComponentType<Props>, owner?: string): () => void {
  const index = BUILTIN_CATEGORIES.findIndex((category) => category.id === id);
  const slot = defineSlot<Props, CategoryMeta>("settings.category/v1");
  return slot.add({ ...BUILTIN_CATEGORIES[index], order: index - BUILTIN_CATEGORIES.length, component }, owner);
}
