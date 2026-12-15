import { createCatalogModuleLoader, createLazySlotComponent, ownerForFeatureRoot } from "../../../features/plugin-kernel/LazyBuiltinSlot";
import { rootOfPluginPath } from "../../../features/plugin-kernel/builtinSlotLoader";
import { builtinPlugins, builtinSwitchesSettled } from "../../../features/plugin-kernel/builtinSwitches";
import type { IslandPageMeta } from "../../../features/plugin-kernel/slots";
import type { IslandFeatures } from "../features";
import type { BuiltinPage } from "../types";
import { pageSlot } from "./pageSlot";

type PageMeta = IslandPageMeta<IslandFeatures, BuiltinPage> & { id: string; order: number };

const pageMetaModules = import.meta.glob<{ islandPage: PageMeta }>(
  "../../../features/*/plugin/page.ts",
  { eager: true },
);
export const islandModules = import.meta.glob("../../../features/*/plugin/island.tsx");
export const islandLoader = createCatalogModuleLoader(islandModules, "island");

let registered = false;

export function registerBuiltinPages(): void {
  if (registered) return;
  registered = true;
  for (const [path, module] of Object.entries(pageMetaModules)) {
    const root = rootOfPluginPath(path);
    if (!root) continue;
    const owner = ownerForFeatureRoot(root);
    const LazyPage = createLazySlotComponent(owner, () =>
      islandLoader.loadRoot(root, builtinPlugins(), builtinSwitchesSettled()),
    );
    pageSlot.add({ ...module.islandPage, component: LazyPage }, owner ?? undefined);
  }
}

registerBuiltinPages();
