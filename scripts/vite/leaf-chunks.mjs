import {
  ASSET_LEAF_RE,
  DEFAULT_REPO_ROOT,
  DESKTOP_REL_ROOTS,
  ISLAND_FIRST_FRAME_REL_ROOTS,
  ISLAND_MAIN_REL_ROOTS,
  KERNEL_ONLY_DIRS,
  PLUGIN_ENTRY_SET,
  SCRIPT_RE,
  SECONDARY_SHELL_REL_ROOTS,
  SETTINGS_REL_ROOTS,
  analyzeLeafGroups,
  assignLatticeChunk,
  inspectFeatureCatalog,
  isEligibleUtilCandidate,
  isI18nCoreModule,
  isLucideBarrel,
  isLucideSharedRuntime,
  isPureRuntimeVirtual,
  isVendorCoreCandidate,
  normPath,
  pruneIncompleteDeps,
} from "./leaf-catalog.mjs";

export { DEFAULT_REPO_ROOT, analyzeLeafGroups, inspectFeatureCatalog, isI18nCoreModule };

function isAssignedDownstream(rawId, chunkByRaw) {
  if (chunkByRaw.has(rawId)) return true;
  if (rawId.startsWith("\0")) return false;
  return isI18nCoreModule(normPath(rawId));
}

function isZeroImportScopedAsset(rawId, scopedPrefixes, meta) {
  if (rawId.startsWith("\0")) return false;
  const clean = normPath(rawId);
  if (!ASSET_LEAF_RE.test(clean) || !scopedPrefixes.some((p) => clean.startsWith(p))) return false;
  const info = meta.getModuleInfo(rawId);
  return Boolean(info) && (info.importedIds?.length ?? 0) === 0 && (info.dynamicallyImportedIds?.length ?? 0) === 0;
}

function collectLayerSinks(allIds, meta, islandSet, chunkByRaw, isCandidate, scopedPrefixes) {
  const sinkDeps = new Map();
  for (const rawId of allIds) {
    if (chunkByRaw.has(rawId) || isPureRuntimeVirtual(rawId)) continue;
    const clean = normPath(rawId.replace(/^\0+/, ""));
    if (!islandSet.has(rawId) || !isCandidate(clean)) continue;
    const info = meta.getModuleInfo(rawId);
    if (!info || info.isEntry) continue;
    const deps = [];
    let ok = true;
    for (const imp of info.importedIds ?? []) {
      if (isAssignedDownstream(imp, chunkByRaw)) continue;
      if (scopedPrefixes && isZeroImportScopedAsset(imp, scopedPrefixes, meta)) continue;
      const impClean = normPath(imp.replace(/^\0+/, ""));
      if (!islandSet.has(imp) || !isCandidate(impClean)) { ok = false; break; }
      deps.push(imp);
    }
    if (ok) sinkDeps.set(rawId, deps);
  }
  return pruneIncompleteDeps(sinkDeps);
}

function assignFeatureChunks({ featureDirs, uiPrefix }, meta, allIds, rawByClean, entryIds, idsForRels, staticClosure, inIsland, settingsSet, panelLazySet, chunkByRaw) {
  const inSecondaryShell = new Set([...staticClosure([...entryIds, ...idsForRels(SECONDARY_SHELL_REL_ROOTS)])].map(normPath));
  const allDynamicRaws = new Set();
  const allDynamicCleans = new Set();
  for (const rawId of allIds) {
    if (rawId.startsWith("\0")) continue;
    for (const dynId of meta.getModuleInfo(rawId)?.dynamicallyImportedIds ?? []) {
      if (!dynId.startsWith("\0")) { allDynamicRaws.add(dynId); allDynamicCleans.add(normPath(dynId)); }
    }
  }
  const islandMainSeeds = idsForRels(ISLAND_MAIN_REL_ROOTS);
  const islandMainCleanSet = new Set(ISLAND_MAIN_REL_ROOTS.map((rel) => `${uiPrefix}${rel}`));
  const rwSeedsByRoot = new Map();
  const rwSeedCleans = new Set();

  for (const root of featureDirs) {
    if (KERNEL_ONLY_DIRS.has(root)) continue;
    const featPrefix = `${uiPrefix}features/${root}/`;
    const cands = [];
    for (const entryName of ["runners.tsx", "widget.tsx"]) {
      const raw = rawByClean.get(`${featPrefix}plugin/${entryName}`);
      if (!raw || !allDynamicRaws.has(raw) || inSecondaryShell.has(normPath(raw))) continue;
      const clos = new Set([...staticClosure([raw])].map(normPath));
      if (clos.has(`${featPrefix}plugin/island.tsx`) || clos.has(`${featPrefix}plugin/settings.tsx`)) continue;
      cands.push(raw);
    }
    if (cands.length > 0) {
      rwSeedsByRoot.set(root, cands);
      for (const raw of cands) rwSeedCleans.add(normPath(raw));
    }
  }

  const tokenSeeds = [];
  if (entryIds.length > 0) tokenSeeds.push(["entry", entryIds, false]);
  if (islandMainSeeds.length > 0) tokenSeeds.push(["island", islandMainSeeds, false]);
  for (const [root, seeds] of rwSeedsByRoot) tokenSeeds.push([`rw:${root}`, seeds, true]);
  for (const dynRaw of allDynamicRaws) {
    const dynClean = normPath(dynRaw);
    if (!islandMainCleanSet.has(dynClean) && !rwSeedCleans.has(dynClean)) tokenSeeds.push([`dyn:${dynClean}`, [dynRaw], false]);
  }

  const tokensByClean = new Map();
  for (const [token, seeds] of tokenSeeds) {
    for (const rawId of staticClosure(seeds)) {
      const clean = normPath(rawId);
      let list = tokensByClean.get(clean);
      if (!list) { list = []; tokensByClean.set(clean, list); }
      list.push(token);
    }
  }
  const sigKeyOf = (clean) => (tokensByClean.get(clean) ?? []).join("|");
  const singleEntrySigKeys = new Set();
  for (const [, seeds, isRw] of tokenSeeds) {
    if (isRw) continue;
    for (const seedRaw of seeds) {
      const sk = sigKeyOf(normPath(seedRaw));
      if (sk) singleEntrySigKeys.add(sk);
    }
  }

  for (const root of featureDirs) {
    if (KERNEL_ONLY_DIRS.has(root)) continue;
    const featPrefix = `${uiPrefix}features/${root}/`;
    const pluginPrefix = `${featPrefix}plugin/`;
    const isPluginEntry = (clean) => clean.startsWith(pluginPrefix) && PLUGIN_ENTRY_SET.has(clean.slice(pluginPrefix.length));
    const rwAllowed = new Set(["island", `rw:${root}`]);
    const validRwCleans = new Set((rwSeedsByRoot.get(root) ?? []).map(normPath).filter((c) => (tokensByClean.get(c) ?? []).every((t) => rwAllowed.has(t))));
    const rwSigKeys = new Set([...validRwCleans].map(sigKeyOf).filter(Boolean));
    const featEntries = [...rawByClean.entries()].filter(([c]) => c.startsWith(featPrefix) && SCRIPT_RE.test(c));

    const strictIntraDeps = (rawId, allowSet) => {
      const info = meta.getModuleInfo(rawId);
      if (!info || info.isEntry) return null;
      const deps = [];
      for (const imp of info.importedIds ?? []) {
        if (isAssignedDownstream(imp, chunkByRaw) || (allowSet && allowSet.has(imp))) continue;
        if (isZeroImportScopedAsset(imp, [featPrefix], meta)) continue;
        if (imp.startsWith("\0")) return null;
        const impClean = normPath(imp);
        if (!impClean.startsWith(featPrefix) || !SCRIPT_RE.test(impClean) || inSecondaryShell.has(impClean)) return null;
        deps.push(imp);
      }
      return deps;
    };

    const stgDeps = new Map();
    for (const [clean, rawId] of featEntries) {
      if (!inIsland.has(clean) || inSecondaryShell.has(clean) || !settingsSet.has(rawId) || chunkByRaw.has(rawId)) continue;
      if (isPluginEntry(clean) || allDynamicCleans.has(clean)) continue;
      const sk = sigKeyOf(clean);
      if (!sk || singleEntrySigKeys.has(sk) || rwSigKeys.has(sk)) continue;
      const deps = strictIntraDeps(rawId, null);
      if (deps !== null) stgDeps.set(rawId, deps);
    }
    pruneIncompleteDeps(stgDeps);
    const assignedCoreRaws = new Set();
    if (stgDeps.size >= 2) {
      for (const rawId of stgDeps.keys()) { chunkByRaw.set(rawId, `feat-${root}-shared`); assignedCoreRaws.add(rawId); }
    }

    const coreDeps = new Map();
    for (const [clean, rawId] of featEntries) {
      if (!inIsland.has(clean) || inSecondaryShell.has(clean) || settingsSet.has(rawId) || chunkByRaw.has(rawId)) continue;
      if (clean.endsWith(".tsx") && panelLazySet.has(rawId)) continue;
      if (isPluginEntry(clean) || allDynamicCleans.has(clean)) continue;
      const sk = sigKeyOf(clean);
      if (!sk || singleEntrySigKeys.has(sk) || rwSigKeys.has(sk)) continue;
      const deps = strictIntraDeps(rawId, assignedCoreRaws);
      if (deps !== null) coreDeps.set(rawId, deps);
    }
    pruneIncompleteDeps(coreDeps);
    if (coreDeps.size >= 2) {
      for (const rawId of coreDeps.keys()) { chunkByRaw.set(rawId, `feat-${root}-core`); assignedCoreRaws.add(rawId); }
    }

    if (validRwCleans.size > 0) {
      const rwDeps = new Map();
      for (const [clean, rawId] of featEntries) {
        if (!inIsland.has(clean) || inSecondaryShell.has(clean) || chunkByRaw.has(rawId) || assignedCoreRaws.has(rawId)) continue;
        if (!validRwCleans.has(clean) && (isPluginEntry(clean) || allDynamicCleans.has(clean))) continue;
        const toks = tokensByClean.get(clean) ?? [];
        if (!toks.includes(`rw:${root}`) || !toks.every((t) => rwAllowed.has(t))) continue;
        const deps = strictIntraDeps(rawId, assignedCoreRaws);
        if (deps !== null) rwDeps.set(rawId, deps);
      }
      pruneIncompleteDeps(rwDeps);
      if (rwDeps.size >= 2) {
        for (const rawId of rwDeps.keys()) chunkByRaw.set(rawId, `feat-${root}-rw`);
      }
    }
  }
}

function buildLeafPlan(staticInfo, meta) {
  const {
    rootDir, uiPrefix, catalog, desktopWidgetRoots, settingsRoots, settingsRunnerRoots,
    mainServiceRoots, desktopServiceRoots, settingsServiceRoots,
    pureUtilDeps, iconsBySourceFile, usedIconFiles,
  } = staticInfo;
  const rootPrefix = `${rootDir}/`;
  const allIds = [...meta.getModuleIds()];
  const rawByClean = new Map();
  const lucideRuntimeIds = [];
  const iconIdByFile = new Map();

  for (const rawId of allIds) {
    if (rawId.startsWith("\0")) continue;
    const clean = normPath(rawId);
    if (!rawByClean.has(clean)) rawByClean.set(clean, rawId);
    if (isLucideSharedRuntime(clean)) lucideRuntimeIds.push(rawId);
    const iconMatch = /\/node_modules\/lucide-react\/dist\/esm\/icons\/([^/]+)$/.exec(clean);
    if (iconMatch && usedIconFiles.has(iconMatch[1])) iconIdByFile.set(iconMatch[1], rawId);
  }

  const neighborsCache = new Map();
  const staticNeighbors = (rawId) => {
    let cached = neighborsCache.get(rawId);
    if (cached) return cached;
    if (rawId.startsWith("\0")) {
      const vNext = [...(meta.getModuleInfo(rawId)?.importedIds ?? [])];
      neighborsCache.set(rawId, vNext);
      return vNext;
    }
    const clean = normPath(rawId);
    if (isLucideBarrel(clean)) { neighborsCache.set(rawId, lucideRuntimeIds); return lucideRuntimeIds; }
    const info = meta.getModuleInfo(rawId);
    const next = [];
    if (info) {
      for (const imp of info.importedIds ?? []) {
        if (!imp.startsWith("\0") && isLucideBarrel(normPath(imp))) for (const rt of lucideRuntimeIds) next.push(rt);
        else next.push(imp);
      }
    }
    const directIcons = iconsBySourceFile.get(clean);
    if (directIcons) {
      for (const iconFile of directIcons) { const iconRaw = iconIdByFile.get(iconFile); if (iconRaw) next.push(iconRaw); }
      for (const rt of lucideRuntimeIds) next.push(rt);
    }
    neighborsCache.set(rawId, next);
    return next;
  };

  const staticClosure = (seedRawIds) => {
    const visited = new Set();
    const queue = [];
    for (const id of seedRawIds) if (id && !visited.has(id)) { visited.add(id); queue.push(id); }
    while (queue.length > 0) {
      const cur = queue.pop();
      for (const nxt of staticNeighbors(cur)) if (!visited.has(nxt)) { visited.add(nxt); queue.push(nxt); }
    }
    return visited;
  };

  const entryIds = allIds.filter((rawId) => {
    if (rawId.startsWith("\0")) return false;
    const clean = normPath(rawId);
    return meta.getModuleInfo(rawId)?.isEntry || clean === `${uiPrefix}main.tsx` || clean === `${uiPrefix}index.html`;
  });

  const idsForRels = (rels) => rels.map((rel) => rawByClean.get(`${uiPrefix}${rel}`)).filter(Boolean);
  const serviceIds = (roots) => roots.map((r) => rawByClean.get(`${uiPrefix}features/${r}/plugin/services.ts`)).filter(Boolean);
  const defaultOnRoots = new Set(catalog.filter((p) => p.defaultOff !== true).map((p) => p.root));
  defaultOnRoots.add("plugin-kernel");

  const islandSet = staticClosure([...entryIds, ...idsForRels(ISLAND_FIRST_FRAME_REL_ROOTS), ...serviceIds(mainServiceRoots)]);
  const desktopShellSet = staticClosure([...entryIds, ...idsForRels(DESKTOP_REL_ROOTS), ...serviceIds(desktopServiceRoots)]);
  const desktopDynamic = [
    ...desktopWidgetRoots.map((r) => rawByClean.get(`${uiPrefix}features/${r}/plugin/widget.tsx`)),
    ...desktopWidgetRoots.map((r) => rawByClean.get(`${uiPrefix}features/${r}/plugin/runners.tsx`)),
  ].filter(Boolean);
  const desktopSet = staticClosure([...desktopShellSet, ...desktopDynamic]);
  const startupSettingsRoots = (settingsRunnerRoots?.length ? settingsRunnerRoots : settingsRoots).filter((r) => defaultOnRoots.has(r));
  const settingsDynamic = startupSettingsRoots
    .map((r) => rawByClean.get(`${uiPrefix}features/${r}/plugin/settings.tsx`))
    .filter(Boolean);
  const settingsSet = staticClosure([...entryIds, ...idsForRels(SETTINGS_REL_ROOTS), ...serviceIds(settingsServiceRoots), ...settingsDynamic]);

  const inIsland = new Set([...islandSet].filter((id) => !id.startsWith("\0")).map(normPath));
  const lazyPanelSeeds = [];
  for (const rawId of allIds) {
    if (rawId.startsWith("\0")) continue;
    for (const dynId of meta.getModuleInfo(rawId)?.dynamicallyImportedIds ?? []) {
      if (dynId.startsWith("\0")) continue;
      const dynClean = normPath(dynId);
      if (dynClean.startsWith(`${uiPrefix}features/`) && !/\/features\/[^/]+\/plugin\/[^/]+$/.test(dynClean)) {
        lazyPanelSeeds.push(dynId);
      }
    }
  }
  const panelLazySet = staticClosure(lazyPanelSeeds);
  const isCoreVendorReachable = (rawId) =>
    isPureRuntimeVirtual(rawId) || (islandSet.has(rawId) && desktopShellSet.has(rawId) && settingsSet.has(rawId));

  const chunkByRaw = new Map();
  for (const rt of lucideRuntimeIds) chunkByRaw.set(rt, "lucide-core-icons");

  const vendorDeps = new Map();
  for (const rawId of allIds) {
    if (chunkByRaw.has(rawId) || !isVendorCoreCandidate(rawId) || !isCoreVendorReachable(rawId)) continue;
    const info = meta.getModuleInfo(rawId);
    if (!info || info.isEntry) continue;
    const deps = [];
    let ok = true;
    for (const imp of info.importedIds ?? []) {
      if (chunkByRaw.has(imp)) continue;
      if (!isVendorCoreCandidate(imp) || !isCoreVendorReachable(imp)) { ok = false; break; }
      deps.push(imp);
    }
    if (ok) vendorDeps.set(rawId, deps);
  }
  pruneIncompleteDeps(vendorDeps);
  for (const rawId of vendorDeps.keys()) chunkByRaw.set(rawId, "vendor-core");

  for (const [iconFile, rawId] of iconIdByFile) {
    const isl = islandSet.has(rawId), dsk = desktopSet.has(rawId), stg = settingsSet.has(rawId);
    if (isl && dsk && stg) chunkByRaw.set(rawId, "lucide-core-icons");
    else if (isl && dsk) chunkByRaw.set(rawId, "lucide-desktop-icons");
    else if (isl && stg) chunkByRaw.set(rawId, "lucide-app-icons");
    else if (isl) chunkByRaw.set(rawId, "lucide-island-icons");
    else if (stg && !dsk && iconFile) chunkByRaw.set(rawId, "lucide-settings-icons");
    else chunkByRaw.set(rawId, "lucide-extra-icons");
  }
  for (const rawId of allIds) {
    if (rawId.startsWith("\0") || chunkByRaw.has(rawId)) continue;
    const clean = normPath(rawId);
    if (isLucideBarrel(clean) || clean.includes("/node_modules/lucide-react/dist/esm/icons/")) {
      chunkByRaw.set(rawId, "lucide-unused");
    }
  }

  const LATTICE_NAMES = {
    core: "utils-core", desktopShell: "utils-desktop", shared: "utils-shared",
    desktop: "ui-widgets", app: "utils-app", island: "utils-island",
  };
  const utilAssetPrefixes = [`${uiPrefix}lib/`, `${uiPrefix}features/plugin-kernel/`];
  const utilSinks = collectLayerSinks(
    allIds, meta, islandSet, chunkByRaw,
    (clean) => isEligibleUtilCandidate(clean, rootPrefix, uiPrefix) || pureUtilDeps.has(clean),
    utilAssetPrefixes,
  );
  for (const rawId of utilSinks.keys()) {
    chunkByRaw.set(rawId, assignLatticeChunk(desktopShellSet.has(rawId), desktopSet.has(rawId), settingsSet.has(rawId), LATTICE_NAMES));
  }

  const componentsPrefix = `${uiPrefix}components/`;
  const uiSinks = collectLayerSinks(
    allIds, meta, islandSet, chunkByRaw,
    (clean) => {
      if (!clean.startsWith(componentsPrefix) || !SCRIPT_RE.test(clean)) return false;
      const rawId = rawByClean.get(clean);
      if (!rawId || (clean.endsWith(".tsx") && panelLazySet.has(rawId))) return false;
      return true;
    },
    [componentsPrefix],
  );
  for (const rawId of uiSinks.keys()) {
    chunkByRaw.set(rawId, assignLatticeChunk(desktopShellSet.has(rawId), desktopSet.has(rawId), settingsSet.has(rawId), LATTICE_NAMES));
  }

  assignFeatureChunks(staticInfo, meta, allIds, rawByClean, entryIds, idsForRels, staticClosure, inIsland, settingsSet, panelLazySet, chunkByRaw);

  const chunkByClean = new Map();
  for (const [rawId, group] of chunkByRaw) {
    chunkByClean.set(rawId, group);
    if (!rawId.startsWith("\0")) chunkByClean.set(normPath(rawId), group);
  }
  return chunkByClean;
}

export function createLeafChunker(rootDir = DEFAULT_REPO_ROOT) {
  const staticInfo = analyzeLeafGroups(rootDir);
  const planByInfoFn = new WeakMap();
  return function leafChunkFor(rawOrCleanId, meta) {
    if (!rawOrCleanId.startsWith("\0") && isLucideSharedRuntime(normPath(rawOrCleanId))) return "lucide-core-icons";
    if (!meta || typeof meta.getModuleInfo !== "function" || typeof meta.getModuleIds !== "function") return undefined;
    let plan = planByInfoFn.get(meta.getModuleInfo);
    if (!plan) { plan = buildLeafPlan(staticInfo, meta); planByInfoFn.set(meta.getModuleInfo, plan); }
    return plan.get(rawOrCleanId) ?? (rawOrCleanId.startsWith("\0") ? undefined : plan.get(normPath(rawOrCleanId)));
  };
}
