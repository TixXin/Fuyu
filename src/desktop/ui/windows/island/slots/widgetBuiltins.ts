import { BUILTIN } from "@fuyu/plugin-base/client/slots";
import { createCatalogModuleLoader, createLazySlotComponent } from "../../../features/plugin-kernel/LazyBuiltinSlot";
import { rootOfPluginPath } from "../../../features/plugin-kernel/builtinSlotLoader";
import {
  builtinPlugins,
  builtinSwitchesSettled,
  cachedBuiltinSwitches,
  whenBuiltinSwitchesReady,
} from "../../../features/plugin-kernel/builtinSwitches";
import type { BuiltinWidget } from "../../../features/plugin-kernel/widgetCatalog";
import { widgetSlot } from "./widget";

const metaModules = import.meta.glob<{ islandWidgets: readonly BuiltinWidget[] }>(
  "../../../features/*/plugin/widgets.ts",
  { eager: true },
);
const widgetModules = import.meta.glob("../../../features/*/plugin/widget.tsx");

export const widgetLoader = createCatalogModuleLoader(widgetModules, "widget");

const compareStrings = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
const rootByWidgetId = new Map<string, string>();
let registered = false;

export function registerBuiltinWidgets(): void {
  if (registered) return;
  registered = true;
  const entries = Object.entries(metaModules)
    .map(([path, module]) => ({ root: rootOfPluginPath(path), module }))
    .filter((entry): entry is { root: string; module: { islandWidgets: readonly BuiltinWidget[] } } => entry.root !== null)
    .sort((a, b) => compareStrings(a.root, b.root));
  for (const { root, module } of entries) {
    for (const meta of module.islandWidgets) {
      rootByWidgetId.set(meta.id, root);
      const owner = meta.owner === BUILTIN ? null : meta.owner;
      const LazyWidget = createLazySlotComponent(
        owner,
        () => widgetLoader.loadRoot(root, builtinPlugins(), builtinSwitchesSettled(), cachedBuiltinSwitches()),
        { isLoaded: () => widgetLoader.hasLoaded(root) },
      );
      widgetSlot.add({ ...meta, component: LazyWidget }, meta.owner);
    }
  }
}

export function widgetRootsForIds(widgetIds: readonly string[]): Set<string> {
  registerBuiltinWidgets();
  const roots = new Set<string>();
  for (const id of widgetIds) {
    const root = rootByWidgetId.get(id);
    if (root) roots.add(root);
  }
  return roots;
}

export async function ensureWidgetsForIds(widgetIds: readonly string[]): Promise<void> {
  const roots = widgetRootsForIds(widgetIds);
  if (roots.size === 0) return;
  if (builtinPlugins() === null && !builtinSwitchesSettled()) {
    const cached = cachedBuiltinSwitches();
    if (cached) {
      void whenBuiltinSwitchesReady();
      await widgetLoader.sync(null, false, roots, cached);
      return;
    }
    await whenBuiltinSwitchesReady();
  }
  await widgetLoader.sync(builtinPlugins(), builtinSwitchesSettled(), roots, cachedBuiltinSwitches());
}

registerBuiltinWidgets();
