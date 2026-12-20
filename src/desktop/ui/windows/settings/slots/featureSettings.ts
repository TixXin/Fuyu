import {
  createCatalogModuleLoader,
  createLazySlotComponent,
  createWatchedBuiltinLoader,
} from "../../../features/plugin-kernel/LazyBuiltinSlot";
import { builtinPlugins, builtinSwitchesSettled, cachedBuiltinSwitches } from "../../../features/plugin-kernel/builtinSwitches";
import { addSettingsCategory } from "../../../features/plugin-kernel/settingsCategories";
import { islandItemStyleId, islandItemStyles, settingsRunners, settingsSections } from "../../../features/plugin-kernel/settingsSlots";
import {
  PAGE_ONLY_SETTINGS_ROOTS,
  SETTINGS_CATEGORY_REGISTRATIONS,
  SETTINGS_RUNNER_REGISTRATIONS,
  SETTINGS_SECTION_REGISTRATIONS,
  SETTINGS_STYLE_REGISTRATIONS,
  settingsOwnersByRoot,
  type SettingsSectionSlotCategory,
} from "./settingsManifest";

const settingsFeatureModules = import.meta.glob("../../../features/*/plugin/settings.tsx");

export const settingsLoader = createCatalogModuleLoader(settingsFeatureModules, "settings", settingsOwnersByRoot());

const sharedRoots = new Set(
  settingsLoader.records.map((record) => record.root).filter((root) => !PAGE_ONLY_SETTINGS_ROOTS.has(root)),
);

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

const settingsWatcher = createWatchedBuiltinLoader([settingsLoader], () => sharedRoots);

export function ensureSettingsBuiltins(): Promise<void> {
  return settingsWatcher.ensure();
}

registerBuiltinSettingsCategories();
