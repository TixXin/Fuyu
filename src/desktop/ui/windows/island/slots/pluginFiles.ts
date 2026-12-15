import { createCatalogModuleLoader } from "../../../features/plugin-kernel/LazyBuiltinSlot";
import { islandLoader, islandModules } from "./pageBuiltins";
import { runnerLoader, runnerModules } from "./runnerBuiltins";
import { LINE_MODULE_OWNERS_BY_ROOT } from "./runnerManifest";

export { islandLoader, islandModules, runnerLoader, runnerModules };

export const lineModules = import.meta.glob("../../../features/*/plugin/line.tsx");
export const sideModules = import.meta.glob("../../../features/*/plugin/side.tsx");
export const overlayModules = import.meta.glob("../../../features/*/plugin/overlay.tsx");

export const lineLoader = createCatalogModuleLoader(lineModules, "line", LINE_MODULE_OWNERS_BY_ROOT);
export const sideLoader = createCatalogModuleLoader(sideModules, "side");
export const overlayLoader = createCatalogModuleLoader(overlayModules, "overlay");
