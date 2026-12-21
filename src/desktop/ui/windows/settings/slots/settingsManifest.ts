import type { SettingsCategory } from "../../../features/plugin-kernel/settingsCategories.ts";

export interface SettingsCategoryRegistration {
  readonly id: SettingsCategory;
  readonly root: string;
  readonly owner: string | null;
}

export type SettingsSectionSlotCategory = SettingsCategory | "desktopForms" | "systemAlerts";

export interface SettingsSectionRegistration {
  readonly id: string;
  readonly category: SettingsSectionSlotCategory;
  readonly order: number;
  readonly root: string;
  readonly owner: string | null;
}

export interface SettingsStyleRegistration {
  readonly item: string;
  readonly order: number;
  readonly root: string;
  readonly owner: string | null;
}

export interface SettingsRunnerRegistration {
  readonly id: string;
  readonly root: string;
  readonly owner: string | null;
}

export const PAGE_ONLY_SETTINGS_ROOTS: ReadonlySet<string> = new Set([
  "actions",
  "ai-services",
  "file-shelf",
  "media",
  "sync",
]);

export const SETTINGS_CATEGORY_REGISTRATIONS: readonly SettingsCategoryRegistration[] = [
  { id: "actions", root: "actions", owner: "actions" },
  { id: "agents", root: "agent-status", owner: "agents" },
  { id: "agentAppearance", root: "agent-status", owner: "agents" },
  { id: "agentRings", root: "agent-status", owner: "agents" },
  { id: "agentSessions", root: "agent-status", owner: "agents" },
  { id: "agentAlerts", root: "agent-status", owner: "agents" },
  { id: "agentNoticeLook", root: "agent-status", owner: "agents" },
  { id: "agentPush", root: "agent-status", owner: "agents" },
  { id: "sounds", root: "agent-status", owner: "agents" },
  { id: "agentApprovals", root: "agent-status", owner: "agents" },
  { id: "agentConnect", root: "agent-status", owner: "agents" },
  { id: "agentRemote", root: "agent-status", owner: "agents" },
  { id: "aiServices", root: "ai-services", owner: null },
  { id: "calendar", root: "calendar", owner: "calendar" },
  { id: "calendarAlerts", root: "calendar", owner: "calendar" },
  { id: "clipboard", root: "clipboard", owner: "clipboard" },
  { id: "clipboardHistory", root: "clipboard", owner: "clipboard" },
  { id: "clipboardSnippets", root: "clipboard", owner: "clipboard" },
  { id: "shelf", root: "file-shelf", owner: "file-shelf" },
  { id: "music", root: "media", owner: "music" },
  { id: "musicLyrics", root: "media", owner: "music" },
  { id: "musicLyricsStyle", root: "media", owner: "music" },
  { id: "messages", root: "messages", owner: "messages" },
  { id: "messagesIm", root: "messages", owner: "messages" },
  { id: "screenshot", root: "screenshot", owner: "screenshot" },
  { id: "screenshotRecord", root: "screenshot", owner: "screenshot" },
  { id: "generalSync", root: "sync", owner: "sync" },
  { id: "timer", root: "timer", owner: "timer" },
  { id: "timerAlerts", root: "timer", owner: "timer" },
  { id: "todos", root: "todos", owner: "todos" },
  { id: "todosReminders", root: "todos", owner: "todos" },
  { id: "todosArchive", root: "todos", owner: "todos" },
  { id: "translation", root: "translation", owner: "translation" },
  { id: "voiceInput", root: "voice-input", owner: "voice-input" },
];

export const SETTINGS_SECTION_REGISTRATIONS: readonly SettingsSectionRegistration[] = [
  { id: "messagesIm.appNotices", category: "messagesIm", order: 20, root: "app-notices", owner: "app-notices" },
  { id: "calendar.shortcuts", category: "calendar", order: 40, root: "calendar", owner: "calendar" },
  { id: "agentAlerts.ccConnect", category: "agentPush", order: 30, root: "cc-connect", owner: "cc-connect" },
  { id: "agents.usage", category: "agentRings", order: 40, root: "claude-usage", owner: "claude-usage" },
  { id: "desktopForms.desktopWidgets", category: "desktopForms", order: 20, root: "desktop-widgets", owner: "desktop-widgets" },
  { id: "appearance.desktopWidgets", category: "appearance", order: 20, root: "desktop-widgets", owner: "desktop-widgets" },
  { id: "generalApi.localApi", category: "generalApi", order: 10, root: "local-api", owner: "local-api" },
  { id: "systemAlerts.peripheralBattery", category: "systemAlerts", order: 20, root: "peripheral-battery", owner: "peripheral-battery" },
  { id: "behavior.collapsed-gestures", category: "behavior", order: 20, root: "plugin-kernel", owner: null },
  { id: "agents.session-ring", category: "agentRings", order: 45, root: "session-ring", owner: "session-ring" },
  { id: "agentRemote.ssh-tunnel", category: "agentRemote", order: 20, root: "ssh-tunnel", owner: "ssh-tunnel" },
  { id: "theme.market", category: "theme", order: 30, root: "theme-market", owner: "theme-market" },
  { id: "todos.shortcuts", category: "todos", order: 15, root: "todos", owner: "todos" },
  { id: "about.updates", category: "about", order: 10, root: "updater", owner: "updater" },
  { id: "about.history", category: "aboutChangelog", order: 20, root: "updater", owner: "updater" },
  { id: "about.community", category: "aboutHelp", order: 10, root: "updater", owner: "updater" },
  { id: "about.contributors", category: "aboutContributors", order: 10, root: "updater", owner: "updater" },
];

export const SETTINGS_STYLE_REGISTRATIONS: readonly SettingsStyleRegistration[] = [
  { item: "center", order: 10, root: "center-pattern", owner: "center-pattern" },
  { item: "usage:", order: 10, root: "claude-usage", owner: "claude-usage" },
  { item: "session-count", order: 10, root: "session-ring", owner: "session-ring" },
  { item: "battery", order: 10, root: "system-widgets", owner: "system-widgets" },
  { item: "bar-clock", order: 9, root: "system-widgets", owner: "system-widgets" },
  { item: "todos-count", order: 10, root: "todos", owner: "todos" },
];

export const SETTINGS_RUNNER_REGISTRATIONS: readonly SettingsRunnerRegistration[] = [
  { id: "agent-status.shortcut-owners", root: "agent-status", owner: "agents" },
  { id: "calendar.shortcut-owners", root: "calendar", owner: "calendar" },
  { id: "clipboard.shortcut-owners", root: "clipboard", owner: "clipboard" },
  { id: "desktop-widgets.bridge", root: "desktop-widgets", owner: "desktop-widgets" },
  { id: "messages.controllers", root: "messages", owner: "messages" },
  { id: "screenshot.shortcut-owners", root: "screenshot", owner: "screenshot" },
  { id: "timer.shortcut-owners", root: "timer", owner: "timer" },
  { id: "todos.save-directory", root: "todos", owner: "todos" },
  { id: "todos.shortcut-owners", root: "todos", owner: "todos" },
  { id: "translation.shortcut-owners", root: "translation", owner: "translation" },
  { id: "voice-input.shortcut-owners", root: "voice-input", owner: "voice-input" },
];

export function settingsOwnersByRoot(): ReadonlyMap<string, readonly (string | null)[]> {
  const byRoot = new Map<string, (string | null)[]>();
  const add = (root: string, owner: string | null) => {
    const list = byRoot.get(root) ?? [];
    if (!list.includes(owner)) list.push(owner);
    byRoot.set(root, list);
  };
  for (const item of SETTINGS_CATEGORY_REGISTRATIONS) add(item.root, item.owner);
  for (const item of SETTINGS_SECTION_REGISTRATIONS) add(item.root, item.owner);
  for (const item of SETTINGS_STYLE_REGISTRATIONS) add(item.root, item.owner);
  for (const item of SETTINGS_RUNNER_REGISTRATIONS) add(item.root, item.owner);
  return byRoot;
}
