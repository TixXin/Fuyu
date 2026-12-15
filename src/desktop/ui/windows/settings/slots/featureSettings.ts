import {
  createCatalogModuleLoader,
  createLazySlotComponent,
  createWatchedBuiltinLoader,
  ownerForFeatureRoot,
} from "../../../features/plugin-kernel/LazyBuiltinSlot";
import { builtinPlugins, builtinSwitchesSettled } from "../../../features/plugin-kernel/builtinSwitches";
import { addSettingsCategory, type SettingsCategory } from "../../../features/plugin-kernel/settingsCategories";
import { islandItemStyleId, islandItemStyles, settingsSections } from "../../../features/plugin-kernel/settingsSlots";

const settingsModules = import.meta.glob("../../../features/*/plugin/settings.tsx");
export const settingsLoader = createCatalogModuleLoader(settingsModules, "settings");

const PAGE_ONLY_SETTINGS_ROOTS = new Set(["actions", "ai-services", "file-shelf", "media"]);

const CATEGORY_REGISTRATIONS: readonly {
  readonly id: SettingsCategory;
  readonly root: string;
  readonly owner?: string | null;
}[] = [
  { id: "actions", root: "actions" },
  { id: "agents", root: "agent-status" },
  { id: "agentAppearance", root: "agent-status" },
  { id: "agentRings", root: "agent-status" },
  { id: "agentSessions", root: "agent-status" },
  { id: "agentAlerts", root: "agent-status" },
  { id: "agentNoticeLook", root: "agent-status" },
  { id: "agentPush", root: "agent-status" },
  { id: "sounds", root: "agent-status" },
  { id: "agentApprovals", root: "agent-status" },
  { id: "agentConnect", root: "agent-status" },
  { id: "agentRemote", root: "agent-status" },
  { id: "aiServices", root: "ai-services", owner: null },
  { id: "calendar", root: "calendar" },
  { id: "calendarAlerts", root: "calendar" },
  { id: "clipboard", root: "clipboard" },
  { id: "clipboardHistory", root: "clipboard" },
  { id: "clipboardSnippets", root: "clipboard" },
  { id: "shelf", root: "file-shelf" },
  { id: "music", root: "media" },
  { id: "musicLyrics", root: "media" },
  { id: "musicLyricsStyle", root: "media" },
  { id: "messages", root: "messages" },
  { id: "messagesIm", root: "messages" },
  { id: "screenshot", root: "screenshot" },
  { id: "screenshotRecord", root: "screenshot" },
  { id: "timer", root: "timer" },
  { id: "timerAlerts", root: "timer" },
  { id: "todos", root: "todos" },
  { id: "todosReminders", root: "todos" },
  { id: "todosArchive", root: "todos" },
  { id: "translation", root: "translation" },
  { id: "voiceInput", root: "voice-input" },
];

const SECTION_REGISTRATIONS: readonly {
  readonly id: string;
  readonly category: SettingsCategory;
  readonly order: number;
  readonly root: string;
}[] = [
  { id: "messagesIm.appNotices", category: "messagesIm", order: 20, root: "app-notices" },
  { id: "agentAlerts.ccConnect", category: "agentPush", order: 30, root: "cc-connect" },
  { id: "agents.usage", category: "agentRings", order: 40, root: "claude-usage" },
  { id: "generalApi.localApi", category: "generalApi", order: 10, root: "local-api" },
  { id: "agents.session-ring", category: "agentRings", order: 45, root: "session-ring" },
  { id: "agentRemote.ssh-tunnel", category: "agentRemote", order: 20, root: "ssh-tunnel" },
  { id: "theme.market", category: "theme", order: 30, root: "theme-market" },
  { id: "about.updates", category: "about", order: 10, root: "updater" },
  { id: "about.history", category: "aboutChangelog", order: 20, root: "updater" },
  { id: "about.community", category: "aboutHelp", order: 10, root: "updater" },
];

const STYLE_REGISTRATIONS: readonly {
  readonly item: string;
  readonly order: number;
  readonly root: string;
}[] = [
  { item: "center", order: 10, root: "center-pattern" },
  { item: "usage:", order: 10, root: "claude-usage" },
  { item: "session-count", order: 10, root: "session-ring" },
];

const sharedRoots = new Set(
  settingsLoader.records.map((record) => record.root).filter((root) => !PAGE_ONLY_SETTINGS_ROOTS.has(root)),
);

const anySettingsSections = settingsSections<object, SettingsCategory>();
let registered = false;

function lazySettingsFor(root: string, owner: string | null) {
  return createLazySlotComponent(owner, () =>
    owner === null
      ? settingsLoader.loadRoot(root, null, true)
      : settingsLoader.loadRoot(root, builtinPlugins(), builtinSwitchesSettled()),
  );
}

export function registerBuiltinSettingsCategories(): void {
  if (registered) return;
  registered = true;
  for (const { id, root, owner: explicitOwner } of CATEGORY_REGISTRATIONS) {
    const owner = explicitOwner !== undefined ? explicitOwner : ownerForFeatureRoot(root);
    addSettingsCategory(id, lazySettingsFor(root, owner), owner ?? undefined);
  }
  for (const { id, category, order, root } of SECTION_REGISTRATIONS) {
    const owner = ownerForFeatureRoot(root);
    anySettingsSections.add({ id, category, order, component: lazySettingsFor(root, owner) }, owner ?? undefined);
  }
  for (const { item, order, root } of STYLE_REGISTRATIONS) {
    const owner = ownerForFeatureRoot(root);
    islandItemStyles.add(
      { id: islandItemStyleId(item), category: "islandLayout", order, component: lazySettingsFor(root, owner) },
      owner ?? undefined,
    );
  }
}

const settingsWatcher = createWatchedBuiltinLoader([settingsLoader], () => sharedRoots);

export function ensureSettingsBuiltins(): Promise<void> {
  return settingsWatcher.ensure();
}

registerBuiltinSettingsCategories();
