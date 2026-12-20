import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const DEFAULT_REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

const KERNEL_ONLY_DIRS = new Set(["plugin-kernel"]);
const PLUGIN_ENTRY_FILES = ["island.tsx", "runners.tsx", "line.tsx", "side.tsx", "overlay.tsx", "widget.tsx", "widgets.ts", "page.ts", "settings.tsx", "services.ts", "onboarding.tsx"];
const ISLAND_FIRST_FRAME_REL_ROOTS = [
  "windows/island/IslandApp.tsx", "windows/island/topEdge.ts", "windows/island/notch.ts", "windows/island/autoIslandForm.ts",
  "features/todos/TodosGate.tsx", "features/todos/todoMigration.ts", "windowServicesLoader.ts",
  "lib/settings-backup/startSettingsClient.ts", "lib/theme/windowFont.ts", "i18n/locales/core-zh-CN.ts",
];
const DESKTOP_REL_ROOTS = [
  "windows/desktop-widgets/DesktopWidgetsApp.tsx", "windows/desktop-widgets/preloadDesktopBuiltins.ts",
  "features/todos/TodosGate.tsx", "windowServicesLoader.ts",
  "lib/settings-backup/startSettingsClient.ts", "lib/theme/windowFont.ts", "i18n/locales/core-zh-CN.ts",
];
const SETTINGS_REL_ROOTS = [
  "windows/settings/SettingsWindow.tsx", "windows/settings/slots/featureSettings.ts",
  "windowServicesLoader.ts", "lib/settings-backup/startSettingsClient.ts",
  "lib/theme/windowFont.ts", "i18n/locales/zh-CN.ts",
];

export function isI18nCoreModule(cleanId) {
  return (
    cleanId.includes("/src/desktop/ui/i18n/sections/") &&
    !cleanId.includes("/src/desktop/ui/i18n/sections/settings/") &&
    !cleanId.endsWith("/src/desktop/ui/i18n/sections/onboarding.ts") &&
    !cleanId.endsWith("/src/desktop/ui/i18n/sections/screenshot.ts") &&
    !cleanId.endsWith("/src/desktop/ui/i18n/sections/common.ts")
  );
}

function normPath(p) {
  return p.split("?")[0].replace(/\\/g, "/");
}

function walkUiFiles(dir, onFile) {
  if (!existsSync(dir)) return;
  for (const ent of readdirSync(dir, { withFileTypes: true })) {
    if (ent.name === "dist" || ent.name === "node_modules") continue;
    const full = path.join(dir, ent.name);
    if (ent.isDirectory()) walkUiFiles(full, onFile);
    if (/\.(?:ts|tsx|mjs)$/.test(ent.name)) onFile(full, ent.name);
  }
}

function parseLucideBarrelMap(rootDir) {
  const nameToIconFile = new Map();
  for (const rel of ["node_modules/lucide-react/dist/esm/icons/index.mjs", "node_modules/lucide-react/dist/esm/lucide-react.mjs"]) {
    const barrel = path.join(rootDir, rel);
    if (!existsSync(barrel)) continue;
    const text = readFileSync(barrel, "utf8");
    for (const match of text.matchAll(/export\s*\{([^}]+)\}\s*from\s*['"]\.(?:\/icons)?\/([^'"]+)['"]/g)) {
      const iconFile = match[2];
      for (const alias of match[1].matchAll(/\bdefault\s+as\s+(\w+)/g)) {
        nameToIconFile.set(alias[1], iconFile);
      }
    }
  }
  return nameToIconFile;
}

function parseServiceList(text, constName) {
  const re = new RegExp(`${constName}(?:\\s*:[^=]+)?\\s*=\\s*\\[([\\s\\S]*?)\\]`);
  const match = re.exec(text);
  return match ? [...match[1].matchAll(/["']([^"']+)["']/g)].map((m) => m[1]) : [];
}

function resolveRelativeScript(fromFile, spec) {
  const cleanSpec = spec.split("?")[0];
  if (!cleanSpec.startsWith(".")) return null;
  const base = path.resolve(path.dirname(fromFile), cleanSpec);
  for (const ext of ["", ".ts", ".mjs", "/index.ts", "/index.mjs"]) {
    const cand = base + ext;
    if (existsSync(cand) && statSync(cand).isFile()) return normPath(cand);
  }
  return null;
}

function pruneIncompleteDeps(depMap) {
  let changed = true;
  while (changed) {
    changed = false;
    for (const [file, deps] of depMap) {
      if (deps.some((d) => !depMap.has(d))) { depMap.delete(file); changed = true; }
    }
  }
  return depMap;
}

function collectPureUtilFiles(uiDir) {
  const candidates = new Map();
  for (const sub of ["utils", "lib"]) {
    walkUiFiles(path.join(uiDir, sub), (full, name) => {
      if (!name.endsWith(".ts") && !name.endsWith(".mjs")) return;
      const norm = normPath(full);
      const text = readFileSync(full, "utf8");
      const deps = [];
      let impure = false;
      for (const m of text.matchAll(/\bimport\s+(?:type\s+[^;]+|(?:[^"']*?from\s+)?["']([^"']+)["'])|\bimport\(\s*["']([^"']+)["']\s*\)/g)) {
        const spec = m[1] ?? m[2];
        if (!spec) continue;
        if (m[2]) { impure = true; break; }
        if (spec.startsWith(".")) {
          const resolved = resolveRelativeScript(full, spec);
          if (!resolved || (!resolved.includes("/src/desktop/ui/utils/") && !resolved.includes("/src/desktop/ui/lib/"))) { impure = true; break; }
          deps.push(resolved);
        } else if (spec !== "react" && !spec.startsWith("@tauri-apps/")) {
          impure = true;
          break;
        }
      }
      if (!impure) candidates.set(norm, deps);
    });
  }
  return pruneIncompleteDeps(candidates);
}

export function inspectFeatureCatalog(rootDir = DEFAULT_REPO_ROOT) {
  const uiDir = path.join(rootDir, "src/desktop/ui");
  const featuresDir = path.join(uiDir, "features");
  const catalogPath = path.join(featuresDir, "builtins.json");
  const catalog = existsSync(catalogPath) ? JSON.parse(readFileSync(catalogPath, "utf8")).plugins : [];
  const pluginByRoot = new Map(catalog.map((p) => [p.root, p]));
  const featureDirs = existsSync(featuresDir)
    ? readdirSync(featuresDir, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => d.name).sort()
    : [];
  const unmappedFeatureDirs = featureDirs.filter((dir) => !pluginByRoot.has(dir) && !KERNEL_ONLY_DIRS.has(dir));
  const missingCatalogDirs = catalog.map((p) => p.root).filter((root) => !featureDirs.includes(root));
  const entriesByRoot = new Map();
  for (const dir of featureDirs) {
    const pluginDir = path.join(featuresDir, dir, "plugin");
    const files = new Set();
    if (existsSync(pluginDir)) {
      for (const name of PLUGIN_ENTRY_FILES) {
        if (existsSync(path.join(pluginDir, name))) files.add(name);
      }
    }
    entriesByRoot.set(dir, files);
  }
  return {
    rootDir: normPath(rootDir),
    catalog,
    pluginByRoot,
    featureDirs,
    unmappedFeatureDirs,
    missingCatalogDirs,
    entriesByRoot,
    desktopWidgetRoots: featureDirs.filter((dir) => entriesByRoot.get(dir)?.has("widget.tsx")),
    sideDockPageRoots: featureDirs.filter((dir) => entriesByRoot.get(dir)?.has("page.ts")),
    settingsRoots: featureDirs.filter((dir) => entriesByRoot.get(dir)?.has("settings.tsx")),
    serviceRoots: featureDirs.filter((dir) => entriesByRoot.get(dir)?.has("services.ts")),
  };
}

export function analyzeLeafGroups(rootDir = DEFAULT_REPO_ROOT) {
  const uiDir = path.join(rootDir, "src/desktop/ui");
  const catalogInfo = inspectFeatureCatalog(rootDir);
  const nameToIconFile = parseLucideBarrelMap(rootDir);
  const iconsBySourceFile = new Map();
  const usedIconFiles = new Set();
  const namespaceLucideFiles = [];

  walkUiFiles(uiDir, (full) => {
    const text = readFileSync(full, "utf8");
    if (!text.includes("lucide-react")) return;
    const norm = normPath(full);
    if (/import\s+\*\s+as\s+\w+\s+from\s*["']lucide-react["']/.test(text)) namespaceLucideFiles.push(norm);
    const fileIcons = new Set();
    for (const match of text.matchAll(/(?:import|export)\s*\{([^}]+)\}\s*from\s*["']lucide-react["']/g)) {
      for (const part of match[1].split(",")) {
        const name = part.replace(/^\s*type\s+/, "").trim().split(/\s+as\s+/)[0]?.trim();
        const mapped = name ? nameToIconFile.get(name) : undefined;
        if (mapped) { fileIcons.add(mapped); usedIconFiles.add(mapped); }
      }
    }
    if (fileIcons.size > 0) iconsBySourceFile.set(norm, [...fileIcons].sort());
  });

  const svcFile = path.join(uiDir, "windowServicesMap.ts");
  const svcText = existsSync(svcFile) ? readFileSync(svcFile, "utf8") : "";
  return {
    ...catalogInfo,
    uiPrefix: `${normPath(uiDir)}/`,
    mainServiceRoots: parseServiceList(svcText, "ALL_SERVICE_FEATURES"),
    desktopServiceRoots: parseServiceList(svcText, "DESKTOP_WIDGETS_SERVICE_FEATURES"),
    settingsServiceRoots: parseServiceList(svcText, "SETTINGS_SERVICE_FEATURES"),
    pureUtilDeps: collectPureUtilFiles(uiDir),
    iconsBySourceFile,
    usedIconFiles,
    namespaceLucideFiles,
  };
}

function isLucideBarrel(clean) {
  return /\/node_modules\/lucide-react\/dist\/esm\/(?:lucide-react|dynamicIconImports|icons\/index)\.mjs$/.test(clean);
}

function isLucideSharedRuntime(clean) {
  return (
    /\/node_modules\/lucide-react\/dist\/esm\/(?:createLucideIcon|Icon|context|defaultAttributes)\.mjs$/.test(clean) ||
    clean.includes("/node_modules/lucide-react/dist/esm/shared/")
  );
}

function isSafeExternalVendor(clean) {
  return (
    clean.includes("/node_modules/react/") ||
    clean.includes("/node_modules/scheduler/") ||
    clean.includes("/node_modules/@tauri-apps/") ||
    isLucideSharedRuntime(clean)
  );
}

function isEligibleSinkCandidate(clean, rootPrefix, uiPrefix) {
  if (!clean.endsWith(".ts") && !clean.endsWith(".mjs")) return false;
  if (
    clean.startsWith(`${uiPrefix}utils/`) ||
    clean.startsWith(`${uiPrefix}lib/`) ||
    clean.startsWith(`${uiPrefix}features/plugin-kernel/`) ||
    clean.startsWith(`${rootPrefix}packages/plugin-base/src/`)
  ) {
    return true;
  }
  return clean.startsWith(`${uiPrefix}features/`) && clean.endsWith("/plugin/owner.ts");
}

function collectSinkModules(rootPrefix, uiPrefix, allIds, meta, pureUtilDeps) {
  const sinkDeps = new Map();
  for (const rawId of allIds) {
    if (rawId.startsWith("\0")) continue;
    const clean = normPath(rawId);
    if (!isEligibleSinkCandidate(clean, rootPrefix, uiPrefix) && !pureUtilDeps.has(clean)) continue;
    const info = meta.getModuleInfo(rawId);
    if (!info || info.isEntry || (info.dynamicallyImportedIds?.length ?? 0) > 0) continue;
    const deps = [];
    let ok = true;
    for (const imp of info.importedIds ?? []) {
      if (imp.startsWith("\0")) continue;
      const impClean = normPath(imp);
      if (isSafeExternalVendor(impClean)) continue;
      if (!isEligibleSinkCandidate(impClean, rootPrefix, uiPrefix) && !pureUtilDeps.has(impClean)) { ok = false; break; }
      deps.push(impClean);
    }
    if (ok) sinkDeps.set(clean, deps);
  }
  return pruneIncompleteDeps(sinkDeps);
}

function buildLeafPlan(staticInfo, meta) {
  const {
    rootDir, uiPrefix, catalog, desktopWidgetRoots, settingsRoots,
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
    const clean = normPath(rawId);
    if (isLucideBarrel(clean)) { neighborsCache.set(rawId, lucideRuntimeIds); return lucideRuntimeIds; }
    const info = meta.getModuleInfo(rawId);
    const next = [];
    if (info) {
      for (const imp of info.importedIds) {
        if (imp.startsWith("\0")) continue;
        if (isLucideBarrel(normPath(imp))) {
          for (const rt of lucideRuntimeIds) next.push(rt);
        } else {
          next.push(imp);
        }
      }
    }
    const directIcons = iconsBySourceFile.get(clean);
    if (directIcons) {
      for (const iconFile of directIcons) {
        const iconRaw = iconIdByFile.get(iconFile);
        if (iconRaw) next.push(iconRaw);
      }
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
    const clean = normPath(rawId);
    return meta.getModuleInfo(rawId)?.isEntry || clean === `${uiPrefix}main.tsx` || clean === `${uiPrefix}index.html`;
  });

  const idsForRels = (rels) => rels.map((rel) => rawByClean.get(`${uiPrefix}${rel}`)).filter(Boolean);
  const serviceIds = (roots) => roots.map((r) => rawByClean.get(`${uiPrefix}features/${r}/plugin/services.ts`)).filter(Boolean);
  const defaultOnRoots = new Set(catalog.filter((p) => p.defaultOff !== true).map((p) => p.root));
  defaultOnRoots.add("plugin-kernel");

  const islandSet = staticClosure([...entryIds, ...idsForRels(ISLAND_FIRST_FRAME_REL_ROOTS), ...serviceIds(mainServiceRoots)]);

  const desktopDynamic = [
    ...desktopWidgetRoots.map((r) => rawByClean.get(`${uiPrefix}features/${r}/plugin/widget.tsx`)),
    ...desktopWidgetRoots.map((r) => rawByClean.get(`${uiPrefix}features/${r}/plugin/runners.tsx`)),
  ].filter(Boolean);
  const desktopSet = staticClosure([...entryIds, ...idsForRels(DESKTOP_REL_ROOTS), ...serviceIds(desktopServiceRoots), ...desktopDynamic]);

  const settingsDynamic = settingsRoots
    .filter((r) => defaultOnRoots.has(r))
    .map((r) => rawByClean.get(`${uiPrefix}features/${r}/plugin/settings.tsx`))
    .filter(Boolean);
  const settingsSet = staticClosure([...entryIds, ...idsForRels(SETTINGS_REL_ROOTS), ...serviceIds(settingsServiceRoots), ...settingsDynamic]);

  const cleanInSet = (set) => new Set([...set].map(normPath));
  const inIsland = cleanInSet(islandSet);
  const inDesktop = cleanInSet(desktopSet);
  const inSettings = cleanInSet(settingsSet);

  const chunkByClean = new Map();
  for (const rt of lucideRuntimeIds) chunkByClean.set(normPath(rt), "lucide-core-icons");

  for (const [iconFile, rawId] of iconIdByFile) {
    const clean = normPath(rawId);
    const isl = inIsland.has(clean);
    const dsk = inDesktop.has(clean);
    const stg = inSettings.has(clean);
    if (isl && dsk && stg) chunkByClean.set(clean, "lucide-core-icons");
    else if (isl && dsk) chunkByClean.set(clean, "lucide-desktop-icons");
    else if (isl && stg) chunkByClean.set(clean, "lucide-app-icons");
    else if (isl) chunkByClean.set(clean, "lucide-island-icons");
    else if (stg && !dsk && iconFile) chunkByClean.set(clean, "lucide-settings-icons");
  }

  const sinkModules = collectSinkModules(rootPrefix, uiPrefix, allIds, meta, pureUtilDeps);
  for (const sinkClean of sinkModules.keys()) {
    const isl = inIsland.has(sinkClean);
    if (!isl) continue;
    const dsk = inDesktop.has(sinkClean);
    const stg = inSettings.has(sinkClean);
    if (dsk && stg) chunkByClean.set(sinkClean, "utils-core");
    else if (dsk) chunkByClean.set(sinkClean, "utils-desktop");
    else if (stg) chunkByClean.set(sinkClean, "utils-app");
    else chunkByClean.set(sinkClean, "utils-island");
  }

  return chunkByClean;
}

export function createLeafChunker(rootDir = DEFAULT_REPO_ROOT) {
  const staticInfo = analyzeLeafGroups(rootDir);
  const planByInfoFn = new WeakMap();
  return function leafChunkFor(cleanId, meta) {
    const clean = normPath(cleanId);
    if (isLucideSharedRuntime(clean)) return "lucide-core-icons";
    if (!meta || typeof meta.getModuleInfo !== "function" || typeof meta.getModuleIds !== "function") {
      return undefined;
    }
    let plan = planByInfoFn.get(meta.getModuleInfo);
    if (!plan) {
      plan = buildLeafPlan(staticInfo, meta);
      planByInfoFn.set(meta.getModuleInfo, plan);
    }
    return plan.get(clean);
  };
}
