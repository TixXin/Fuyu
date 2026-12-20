import {
  createCatalogModuleLoader,
  createLazySlotComponent,
  createWatchedBuiltinLoader,
} from "../../../features/plugin-kernel/LazyBuiltinSlot";
import { builtinPlugins, builtinSwitchesSettled, cachedBuiltinSwitches } from "../../../features/plugin-kernel/builtinSwitches";
import { addSettingsCategory } from "../../../features/plugin-kernel/settingsCategories";
import { islandItemStyleId, islandItemStyles, settingsRunners, settingsSections } from "../../../features/plugin-kernel/settingsSlots";
import { settingsCategoryFor } from "../categories";
import { aboutTabPage, peekFocusRequest } from "../storage";
import {
  SETTINGS_CATEGORY_REGISTRATIONS,
  SETTINGS_RUNNER_REGISTRATIONS,
  SETTINGS_SECTION_REGISTRATIONS,
  SETTINGS_STYLE_REGISTRATIONS,
  settingsOwnersByRoot,
  type SettingsSectionSlotCategory,
} from "./settingsManifest";

const settingsFeatureModules = import.meta.glob("../../../features/*/plugin/settings.tsx");

export const settingsLoader = createCatalogModuleLoader(settingsFeatureModules, "settings", settingsOwnersByRoot());

const runnerRoots = new Set(SETTINGS_RUNNER_REGISTRATIONS.map((item) => item.root));

const anySettingsSections = settingsSections<object, SettingsSectionSlotCategory>();
let registered = false;

function lazySettingsFor(root: string, owner: string | null) {
  return createLazySlotComponent(
    owner,
    () =>
      owner === null
        ? settingsLoader.loadRoot(root, null, true)
        : settingsLoader.loadRoot(root, builtinPlugins(), builtinSwitchesSettled(), cachedBuiltinSwitches()),
    { isLoaded: () => settingsLoader.hasLoaded(root) },
  );
}

export function registerBuiltinSettingsCategories(): void {
  if (registered) return;
  registered = true;
  for (const { id, root, owner } of SETTINGS_CATEGORY_REGISTRATIONS) {
    addSettingsCategory(id, lazySettingsFor(root, owner), owner ?? undefined);
  }
  for (const { id, category, order, root, owner } of SETTINGS_SECTION_REGISTRATIONS) {
    anySettingsSections.add({ id, category, order, component: lazySettingsFor(root, owner) }, owner ?? undefined);
  }
  for (const { item, order, root, owner } of SETTINGS_STYLE_REGISTRATIONS) {
    islandItemStyles.add(
      { id: islandItemStyleId(item), category: "islandLayout", order, component: lazySettingsFor(root, owner) },
      owner ?? undefined,
    );
  }
  for (const { id, root, owner } of SETTINGS_RUNNER_REGISTRATIONS) {
    settingsRunners.add({ id, component: lazySettingsFor(root, owner) }, owner ?? undefined);
  }
}

function startupSettingsRoots(): ReadonlySet<string> {
  if (typeof window === "undefined") return runnerRoots;
  const req = peekFocusRequest();
  if (!req) return runnerRoots;
  const target =
    req.section === "updates"
      ? aboutTabPage(req.tab ?? "overview")
      : req.section === "savePath"
        ? "todosArchive"
        : settingsCategoryFor(req.section);
  if (!target) return runnerRoots;
  const roots = new Set(runnerRoots);
  for (const item of SETTINGS_CATEGORY_REGISTRATIONS) {
    if (item.id === target) roots.add(item.root);
  }
  for (const item of SETTINGS_SECTION_REGISTRATIONS) {
    if (item.category === target) roots.add(item.root);
  }
  if (target === "islandLayout") {
    for (const item of SETTINGS_STYLE_REGISTRATIONS) roots.add(item.root);
  }
  return roots;
}

const settingsWatcher = createWatchedBuiltinLoader([settingsLoader], startupSettingsRoots);

export function ensureSettingsBuiltins(): Promise<void> {
  return settingsWatcher.ensure();
}

registerBuiltinSettingsCategories();
