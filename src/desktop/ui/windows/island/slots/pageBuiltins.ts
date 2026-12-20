import { createCatalogModuleLoader, createLazySlotComponent, ownerForFeatureRoot } from "../../../features/plugin-kernel/LazyBuiltinSlot";
import { rootOfPluginPath } from "../../../features/plugin-kernel/builtinSlotLoader";
import { builtinPlugins, builtinSwitchesSettled, cachedBuiltinSwitches } from "../../../features/plugin-kernel/builtinSwitches";
import type { IslandPageMeta } from "../../../features/plugin-kernel/slots";
import type { IslandFeatures } from "../features";
import type { BuiltinPage } from "../types";
import { pageSlot } from "./pageSlot";

export const islandModules = import.meta.glob(
  "../../../features/{actions,agent-status,ask,calendar,clipboard,file-shelf,media,messages,screenshot,search,text-actions,timer,todos,translation}/plugin/island.tsx",
);

export const islandLoader = createCatalogModuleLoader(islandModules, "island-page");

type PageMeta = IslandPageMeta<IslandFeatures, BuiltinPage> & { id: string; order: number };

const pageMetaModules = import.meta.glob<{ islandPage: PageMeta }>(
  "../../../features/*/plugin/page.ts",
  { eager: true },
);

const compareStrings = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);

let registered = false;

export function registerBuiltinPages(): void {
  if (registered) return;
  registered = true;
  const entries = Object.entries(pageMetaModules)
    .map(([path, module]) => ({ root: rootOfPluginPath(path), module }))
    .filter((entry): entry is { root: string; module: { islandPage: PageMeta } } => entry.root !== null)
    .sort((a, b) => compareStrings(a.root, b.root));
  for (const { root, module } of entries) {
    const owner = ownerForFeatureRoot(root);
    const LazyPage = createLazySlotComponent(
      owner,
      () => islandLoader.loadRoot(root, builtinPlugins(), builtinSwitchesSettled(), cachedBuiltinSwitches()),
      { isLoaded: () => islandLoader.hasLoaded(root) },
    );
    pageSlot.add({ ...module.islandPage, component: LazyPage }, owner ?? undefined);
  }
}

registerBuiltinPages();
