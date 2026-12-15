import { islandFeatureModules } from "virtual:fuyu-island-bundles";
import { createCatalogModuleLoader } from "../../../features/plugin-kernel/LazyBuiltinSlot";
import { ISLAND_MODULE_OWNERS_BY_ROOT, LINE_MODULE_OWNERS_BY_ROOT, runnerOwnersByRoot } from "./runnerManifest";

function mergedOwnersByRoot(): ReadonlyMap<string, readonly (string | null)[]> {
  const result = new Map<string, (string | null)[]>();
  const add = (root: string, owners: readonly (string | null)[]) => {
    const list = result.get(root) ?? [];
    for (const owner of owners) {
      if (!list.includes(owner)) list.push(owner);
    }
    result.set(root, list);
  };
  for (const [root, owners] of runnerOwnersByRoot()) add(root, owners);
  for (const [root, owners] of ISLAND_MODULE_OWNERS_BY_ROOT) add(root, owners);
  for (const [root, owners] of LINE_MODULE_OWNERS_BY_ROOT) add(root, owners);
  return result;
}

export const islandFeatureLoader = createCatalogModuleLoader(
  islandFeatureModules,
  "island-feature",
  mergedOwnersByRoot(),
);
export const islandModules = islandFeatureModules;
export const runnerModules = islandFeatureModules;
export const islandLoader = islandFeatureLoader;
export const runnerLoader = islandFeatureLoader;
export const lineLoader = islandFeatureLoader;
export const sideLoader = islandFeatureLoader;
export const overlayLoader = islandFeatureLoader;
