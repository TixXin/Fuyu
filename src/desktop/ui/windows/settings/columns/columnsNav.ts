import type { SettingsCategory, SettingsFeature } from "../../../features/plugin-kernel/settingsCategories.ts";
import type { SettingsLayoutNavText } from "../../../i18n/sections/settings/layoutNav.ts";

export type ColumnsAreaId = keyof SettingsLayoutNavText["columns"]["areas"];
export type ColumnsSectionId = keyof SettingsLayoutNavText["columns"]["sections"];
export type ColumnsLeafId = keyof SettingsLayoutNavText["columns"]["leaves"];

export interface ColumnsLeaf {
  readonly id: ColumnsLeafId;
  readonly pages: readonly SettingsCategory[];
  readonly feature?: SettingsFeature;
}

export interface ColumnsSection {
  readonly id: ColumnsSectionId | null;
  readonly leaves: readonly ColumnsLeaf[];
}

export interface ColumnsArea {
  readonly id: ColumnsAreaId;
  readonly master?: SettingsFeature;
  readonly footer?: boolean;
  readonly sections: readonly ColumnsSection[];
}

export const COLUMNS_HOME: SettingsCategory = "todos";

export const COLUMNS_SKIPPED: readonly SettingsCategory[] = ["overview"];

export const COLUMNS_AREAS: readonly ColumnsArea[] = [
  {
    id: "features",
    sections: [
      {
        id: "builtin",
        leaves: [
          { id: "todos", pages: ["todos", "todosArchive"], feature: "todos" },
          { id: "calendar", pages: ["calendar"], feature: "calendar" },
          { id: "messages", pages: ["messagesIm"] },
          { id: "timer", pages: ["timer"] },
          { id: "music", pages: ["music", "musicLyrics", "musicLyricsStyle"], feature: "music" },
          { id: "clipboard", pages: ["clipboard", "clipboardHistory", "clipboardSnippets"], feature: "clipboard" },
          { id: "screenshot", pages: ["screenshot", "screenshotRecord"], feature: "screenshot" },
          { id: "translation", pages: ["translation"], feature: "translation" },
          { id: "voiceInput", pages: ["voiceInput"], feature: "voiceInput" },
          { id: "shelf", pages: ["shelf"], feature: "shelf" },
          { id: "actions", pages: ["actions"] },
        ],
      },
      {
        id: "plugins",
        leaves: [
          { id: "plugins", pages: ["pluginsV3"] },
          { id: "pluginSettings", pages: ["pluginSettings"] },
          { id: "pluginMarket", pages: ["pluginMarket"] },
        ],
      },
    ],
  },
  {
    id: "island",
    sections: [
      {
        id: "look",
        leaves: [
          { id: "theme", pages: ["theme"] },
          { id: "material", pages: ["themeStyle"] },
          { id: "collapsed", pages: ["islandLayout", "islandDisplay"] },
          { id: "panel", pages: ["islandPanel"] },
        ],
      },
      {
        id: "behavior",
        leaves: [
          { id: "position", pages: ["appearance"] },
          { id: "open", pages: ["behavior"] },
          { id: "tuck", pages: ["behaviorTuck", "behaviorPower"] },
          { id: "motion", pages: ["behaviorMotion"] },
        ],
      },
      { id: "surfaces", leaves: [{ id: "sideDocks", pages: ["sideDocks"] }] },
    ],
  },
  {
    id: "ai",
    master: "agents",
    sections: [
      { id: "models", leaves: [{ id: "aiServices", pages: ["aiServices"] }] },
      {
        id: "agent",
        leaves: [
          { id: "connect", pages: ["agents", "agentConnect"] },
          { id: "approvals", pages: ["agentApprovals"] },
          { id: "sessions", pages: ["agentAppearance", "agentSessions"] },
          { id: "quota", pages: ["agentRings"] },
          { id: "remote", pages: ["agentRemote"] },
        ],
      },
    ],
  },
  {
    id: "notify",
    sections: [
      { id: null, leaves: [{ id: "noticeOverview", pages: ["noticeCenter"] }] },
      {
        id: "sources",
        leaves: [
          { id: "noticeTodos", pages: ["todosReminders"] },
          { id: "noticeCalendar", pages: ["calendarAlerts"] },
          { id: "noticeMessages", pages: ["messages"] },
          { id: "noticeTimer", pages: ["timerAlerts"] },
          { id: "noticeAgent", pages: ["agentAlerts"] },
          { id: "noticeSystem", pages: ["behaviorAlerts"] },
        ],
      },
      {
        id: "ways",
        leaves: [
          { id: "noticeLook", pages: ["agentNoticeLook"] },
          { id: "sounds", pages: ["sounds"] },
          { id: "push", pages: ["agentPush"] },
        ],
      },
    ],
  },
  {
    id: "shortcuts",
    sections: [
      {
        id: null,
        leaves: [
          { id: "shortcutsGlobal", pages: ["shortcuts"] },
          { id: "shortcutsIsland", pages: ["shortcutsIsland"] },
          { id: "shortcutsReference", pages: ["shortcutsReference"] },
        ],
      },
    ],
  },
  {
    id: "general",
    sections: [
      {
        id: null,
        leaves: [
          { id: "startup", pages: ["general"] },
          { id: "data", pages: ["generalData"] },
          { id: "sync", pages: ["generalSync"] },
          { id: "network", pages: ["generalNetwork"] },
          { id: "api", pages: ["generalApi"] },
          { id: "changed", pages: ["changed"] },
        ],
      },
    ],
  },
  {
    id: "about",
    footer: true,
    sections: [
      {
        id: null,
        leaves: [
          { id: "version", pages: ["about"] },
          { id: "changelog", pages: ["aboutChangelog"] },
          { id: "pluginSystem", pages: ["aboutPlugins"] },
          { id: "help", pages: ["aboutHelp"] },
          { id: "contributors", pages: ["aboutContributors"] },
          { id: "memory", pages: ["pluginDiagnostics"] },
        ],
      },
    ],
  },
];

export interface ColumnsPlace {
  readonly area: ColumnsArea;
  readonly leaf: ColumnsLeaf;
}

export function columnsLeaves(area: ColumnsArea): ColumnsLeaf[] {
  return area.sections.flatMap((section) => section.leaves);
}

export function columnsPlaceOf(page: string, areas: readonly ColumnsArea[] = COLUMNS_AREAS): ColumnsPlace | null {
  for (const area of areas) {
    for (const leaf of columnsLeaves(area)) {
      if ((leaf.pages as readonly string[]).includes(page)) return { area, leaf };
    }
  }
  return null;
}

export function columnsPages(areas: readonly ColumnsArea[] = COLUMNS_AREAS): SettingsCategory[] {
  return areas.flatMap((area) => columnsLeaves(area).flatMap((leaf) => leaf.pages));
}

export function firstOpenPage(leaf: ColumnsLeaf, usable: (page: SettingsCategory) => boolean): SettingsCategory | null {
  return leaf.pages.find(usable) ?? null;
}

export function firstAreaPage(area: ColumnsArea, usable: (page: SettingsCategory) => boolean): SettingsCategory | null {
  for (const leaf of columnsLeaves(area)) {
    const page = firstOpenPage(leaf, usable);
    if (page) return page;
  }
  return null;
}
