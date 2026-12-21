import type { SettingsCategory, SettingsFeature } from "../../../features/plugin-kernel/settingsCategories.ts";
import type { SettingsLayoutNavText } from "../../../i18n/sections/settings/layoutNav.ts";

export type SevenEntryId = keyof SettingsLayoutNavText["seven"]["entries"];
export type SevenSegmentId = keyof SettingsLayoutNavText["seven"]["segments"];
export type SevenPluginModuleId = keyof SettingsLayoutNavText["seven"]["modules"];
export type SevenBuiltinModuleId =
  | "todos"
  | "calendar"
  | "messages"
  | "timer"
  | "music"
  | "clipboard"
  | "screenshot"
  | "translation"
  | "voiceInput"
  | "shelf";
export type SevenModuleId = SevenBuiltinModuleId | SevenPluginModuleId;
export type SevenModuleGroup = "builtin" | "plugins";

export interface SevenModule {
  readonly id: SevenModuleId;
  readonly group: SevenModuleGroup;
  readonly pages: readonly SettingsCategory[];
  readonly feature?: SettingsFeature;
}

export interface SevenSegment {
  readonly id: SevenSegmentId;
  readonly pages: readonly SettingsCategory[];
  readonly modules?: readonly SevenModule[];
}

export interface SevenEntry {
  readonly id: SevenEntryId;
  readonly footer?: boolean;
  readonly pages?: readonly SettingsCategory[];
  readonly subPages?: readonly SettingsCategory[];
  readonly segments?: readonly SevenSegment[];
}

export interface SevenPlace {
  readonly entry: SevenEntry;
  readonly segment: SevenSegment | null;
  readonly module: SevenModule | null;
  readonly subPage: boolean;
}

export const SEVEN_HOME: SettingsCategory = "overview";

export const SEVEN_MODULES: readonly SevenModule[] = [
  { id: "todos", group: "builtin", pages: ["todos", "todosArchive"], feature: "todos" },
  { id: "calendar", group: "builtin", pages: ["calendar"], feature: "calendar" },
  { id: "messages", group: "builtin", pages: ["messagesIm"] },
  { id: "timer", group: "builtin", pages: ["timer"] },
  { id: "music", group: "builtin", pages: ["music", "musicLyrics", "musicLyricsStyle"], feature: "music" },
  { id: "clipboard", group: "builtin", pages: ["clipboard", "clipboardHistory", "clipboardSnippets"], feature: "clipboard" },
  { id: "screenshot", group: "builtin", pages: ["screenshot", "screenshotRecord"], feature: "screenshot" },
  { id: "translation", group: "builtin", pages: ["translation"], feature: "translation" },
  { id: "voiceInput", group: "builtin", pages: ["voiceInput"], feature: "voiceInput" },
  { id: "shelf", group: "builtin", pages: ["shelf"], feature: "shelf" },
  { id: "installed", group: "plugins", pages: ["pluginsV3"] },
  { id: "pluginSettings", group: "plugins", pages: ["pluginSettings"] },
];

export const SEVEN_ENTRIES: readonly SevenEntry[] = [
  {
    id: "overview",
    pages: ["overview"],
    subPages: ["changed"],
  },
  {
    id: "desktop",
    segments: [
      { id: "desktopLook", pages: ["theme", "themeStyle"] },
      { id: "desktopLayout", pages: ["islandLayout", "islandPanel", "islandDisplay", "sideDocks"] },
      { id: "desktopFeel", pages: ["appearance", "behavior", "behaviorMotion", "behaviorTuck", "behaviorPower"] },
    ],
  },
  {
    id: "modules",
    segments: [
      { id: "modulesMine", pages: [], modules: SEVEN_MODULES },
      { id: "modulesMarket", pages: ["pluginMarket"] },
      { id: "modulesActions", pages: ["actions"] },
    ],
  },
  {
    id: "ai",
    segments: [
      { id: "aiModels", pages: ["aiServices"] },
      { id: "aiAgents", pages: ["agents", "agentConnect", "agentApprovals"] },
      { id: "aiSessions", pages: ["agentAppearance", "agentSessions", "agentRings"] },
      { id: "aiRemote", pages: ["agentRemote"] },
    ],
  },
  {
    id: "notify",
    segments: [
      { id: "notifyControl", pages: ["noticeCenter", "todosReminders", "calendarAlerts", "messages", "timerAlerts", "agentAlerts", "behaviorAlerts"] },
      { id: "notifyLook", pages: ["agentNoticeLook", "sounds"] },
      { id: "notifyPush", pages: ["agentPush"] },
    ],
  },
  {
    id: "shortcuts",
    pages: ["shortcuts", "shortcutsIsland", "shortcutsReference"],
  },
  {
    id: "system",
    segments: [
      { id: "systemGeneral", pages: ["general", "generalSync"] },
      { id: "systemData", pages: ["generalData", "generalNetwork"] },
      { id: "systemApi", pages: ["generalApi"] },
      { id: "systemDiag", pages: ["pluginDiagnostics"] },
    ],
  },
  {
    id: "about",
    footer: true,
    pages: ["about", "aboutChangelog", "aboutPlugins", "aboutHelp", "aboutContributors"],
  },
];

export function sevenSegmentPages(segment: SevenSegment): SettingsCategory[] {
  if (segment.modules) return segment.modules.flatMap((mod) => mod.pages);
  return [...segment.pages];
}

export function sevenEntryPages(entry: SevenEntry): SettingsCategory[] {
  const main = entry.segments ? entry.segments.flatMap(sevenSegmentPages) : [...(entry.pages ?? [])];
  return entry.subPages ? [...main, ...entry.subPages] : main;
}

export function sevenPages(entries: readonly SevenEntry[] = SEVEN_ENTRIES): SettingsCategory[] {
  return entries.flatMap(sevenEntryPages);
}

export function sevenPlaceOf(page: string, entries: readonly SevenEntry[] = SEVEN_ENTRIES): SevenPlace | null {
  for (const entry of entries) {
    if (entry.pages && (entry.pages as readonly string[]).includes(page)) {
      return { entry, segment: null, module: null, subPage: false };
    }
    if (entry.subPages && (entry.subPages as readonly string[]).includes(page)) {
      return { entry, segment: null, module: null, subPage: true };
    }
    if (!entry.segments) continue;
    for (const segment of entry.segments) {
      if (segment.modules) {
        for (const mod of segment.modules) {
          if ((mod.pages as readonly string[]).includes(page)) {
            return { entry, segment, module: mod, subPage: false };
          }
        }
      } else if ((segment.pages as readonly string[]).includes(page)) {
        return { entry, segment, module: null, subPage: false };
      }
    }
  }
  return null;
}

export function firstModulePage(mod: SevenModule, usable: (page: SettingsCategory) => boolean): SettingsCategory | null {
  return mod.pages.find(usable) ?? null;
}

export function firstSegmentPage(segment: SevenSegment, usable: (page: SettingsCategory) => boolean): SettingsCategory | null {
  if (segment.modules) {
    for (const mod of segment.modules) {
      const page = firstModulePage(mod, usable);
      if (page) return page;
    }
    return null;
  }
  return segment.pages.find(usable) ?? null;
}

export function firstEntryPage(entry: SevenEntry, usable: (page: SettingsCategory) => boolean): SettingsCategory | null {
  if (entry.segments) {
    for (const segment of entry.segments) {
      const page = firstSegmentPage(segment, usable);
      if (page) return page;
    }
    return null;
  }
  return (entry.pages ?? []).find(usable) ?? null;
}

export function sevenModuleLabel(mod: SevenModule, text: SettingsLayoutNavText): string {
  return mod.group === "plugins"
    ? text.seven.modules[mod.id as SevenPluginModuleId]
    : text.columns.leaves[mod.id as SevenBuiltinModuleId];
}
