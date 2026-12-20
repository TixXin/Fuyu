import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const DEFAULT_REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
export const KERNEL_ONLY_DIRS = new Set(["plugin-kernel"]);
export const PLUGIN_ENTRY_FILES = [
  "island.tsx", "runners.tsx", "line.tsx", "side.tsx", "overlay.tsx",
  "widget.tsx", "widgets.ts", "page.ts", "settings.tsx", "services.ts", "onboarding.tsx", "tray.ts",
];
export const PLUGIN_ENTRY_SET = new Set(PLUGIN_ENTRY_FILES);
export const SCRIPT_RE = /\.(?:ts|tsx|mjs|js)$/;
export const ASSET_LEAF_RE = /\.(?:css|svg|png|webp|jpg|jpeg|gif|json)$/;
const DEV_KERNEL_RE = /\/features\/plugin-kernel\/(?:ipcLedger|diagnostics)\.ts$|\/devIsland|\/devRemount|\/devReload\.ts$/;

export const ISLAND_MAIN_REL_ROOTS = [
  "windows/island/IslandApp.tsx", "windows/island/topEdge.ts", "windows/island/notch.ts", "windows/island/autoIslandForm.ts",
];
export const ISLAND_FIRST_FRAME_REL_ROOTS = [
  ...ISLAND_MAIN_REL_ROOTS,
  "features/todos/TodosGate.tsx", "features/todos/todoMigration.ts", "windowServicesLoader.ts",
  "lib/settings-backup/startSettingsClient.ts", "lib/theme/windowFont.ts", "i18n/locales/core-zh-CN.ts",
];
export const DESKTOP_REL_ROOTS = [
  "windows/desktop-widgets/DesktopWidgetsApp.tsx",
  "features/todos/TodosGate.tsx", "windowServicesLoader.ts",
  "lib/settings-backup/startSettingsClient.ts", "lib/theme/windowFont.ts", "i18n/locales/core-zh-CN.ts",
];
export const SETTINGS_REL_ROOTS = [
  "windows/settings/SettingsWindow.tsx", "windows/settings/slots/featureSettings.ts",
  "windowServicesLoader.ts", "lib/settings-backup/startSettingsClient.ts",
  "lib/theme/windowFont.ts", "i18n/locales/zh-CN.ts",
];
export const SECONDARY_SHELL_REL_ROOTS = [
  "windows/desktop-widgets/DesktopWidgetsApp.tsx", "windows/side-dock/SideDockWindow.tsx",
  "windows/settings/SettingsWindow.tsx", "windows/settings/slots/featureSettings.ts", "windows/settings/api.ts",
  "features/todos/TodosGate.tsx", "features/todos/todoMigration.ts", "windowServicesLoader.ts",
  "lib/settings-backup/startSettingsClient.ts", "lib/theme/windowFont.ts",
  "i18n/locales/core-zh-CN.ts", "i18n/locales/zh-CN.ts", "i18n/locales/core-en.ts", "i18n/locales/en.ts",
];

export function normPath(p) {
  return p.split("?")[0].replace(/\\/g, "/").replace(/\/+$/, "");
}

export function isI18nCoreModule(cleanId) {
  return (
    cleanId.includes("/src/desktop/ui/i18n/sections/") &&
    !cleanId.includes("/src/desktop/ui/i18n/sections/settings/") &&
    !cleanId.endsWith("/src/desktop/ui/i18n/sections/onboarding.ts") &&
    !cleanId.endsWith("/src/desktop/ui/i18n/sections/screenshot.ts") &&
    !cleanId.endsWith("/src/desktop/ui/i18n/sections/common.ts")
  );
}

export function isLucideBarrel(clean) {
  return /\/node_modules\/lucide-react\/dist\/esm\/(?:lucide-react|dynamicIconImports|icons\/index)\.mjs$/.test(clean);
}

export function isLucideSharedRuntime(clean) {
  return (
    /\/node_modules\/lucide-react\/dist\/esm\/(?:createLucideIcon|Icon|context|defaultAttributes)\.mjs$/.test(clean) ||
    clean.includes("/node_modules/lucide-react/dist/esm/shared/")
  );
}

export function isPureRuntimeVirtual(rawId) {
  return (
    rawId.startsWith("\0vite/preload-helper") ||
    rawId.startsWith("\0commonjsHelpers") ||
    rawId === "\0fuyu-empty-dev-i18n" ||
    rawId === "\0fuyu-empty-translations"
  );
}

export function isVendorCoreCandidate(rawId) {
  if (isPureRuntimeVirtual(rawId)) return true;
  const clean = normPath(rawId.replace(/^\0+/, ""));
  return (
    clean.includes("/node_modules/react/") ||
    clean.includes("/node_modules/react-dom/") ||
    clean.includes("/node_modules/scheduler/") ||
    clean.includes("/node_modules/@tauri-apps/")
  );
}

export function isEligibleUtilCandidate(clean, _rootPrefix, uiPrefix) {
  if (clean === `${uiPrefix}features/builtins.json`) return true;
  if (clean.includes("/node_modules/@tauri-apps/")) return true;
  if (!SCRIPT_RE.test(clean)) return false;
  if (DEV_KERNEL_RE.test(clean)) return false;
  if (clean.startsWith(`${uiPrefix}i18n/`)) {
    return !clean.startsWith(`${uiPrefix}i18n/locales/`) && !clean.startsWith(`${uiPrefix}i18n/sections/`);
  }
  if (
    clean.startsWith(`${uiPrefix}utils/`) ||
    clean.startsWith(`${uiPrefix}lib/`) ||
    clean.startsWith(`${uiPrefix}features/plugin-kernel/`)
  ) {
    return true;
  }
  return clean.startsWith(`${uiPrefix}features/`) && /\/plugin\/(?:owner|widgets|page)\.ts$/.test(clean);
}

export function assignLatticeChunk(dskShell, dsk, stg, names) {
  if (dskShell && stg) return names.core;
  if (dskShell) return names.desktopShell;
  if (dsk && stg) return names.shared;
  if (dsk) return names.desktop;
  if (stg) return names.app;
  return names.island;
}

export function pruneIncompleteDeps(depMap) {
  let changed = true;
  while (changed) {
    changed = false;
    for (const [file, deps] of depMap) {
      if (deps.some((d) => !depMap.has(d))) {
        depMap.delete(file);
        changed = true;
      }
    }
  }
  return depMap;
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
      for (const alias of match[1].matchAll(/\bdefault\s+as\s+(\w+)/g)) nameToIconFile.set(alias[1], iconFile);
    }
  }
  return nameToIconFile;
}

function parseServiceList(text, constName) {
  const re = new RegExp(`${constName}(?:\\s*:[^=]+)?\\s*=\\s*\\[([\\s\\S]*?)\\]`);
  const match = re.exec(text);
  return match ? [...match[1].matchAll(/["']([^"']+)["']/g)].map((m) => m[1]) : [];
}

function parseSettingsRunnerRoots(text) {
  const block = /SETTINGS_RUNNER_REGISTRATIONS[\s\S]*?=\s*\[([\s\S]*?)\]/.exec(text)?.[1] ?? "";
  return [...new Set([...block.matchAll(/\broot:\s*["']([^"']+)["']/g)].map((m) => m[1]))].sort();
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
      for (const name of PLUGIN_ENTRY_FILES) if (existsSync(path.join(pluginDir, name))) files.add(name);
    }
    entriesByRoot.set(dir, files);
  }
  return {
    rootDir: normPath(rootDir), catalog, pluginByRoot, featureDirs, unmappedFeatureDirs, missingCatalogDirs, entriesByRoot,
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
  const settingsManifestFile = path.join(uiDir, "windows/settings/slots/settingsManifest.ts");
  const settingsManifestText = existsSync(settingsManifestFile) ? readFileSync(settingsManifestFile, "utf8") : "";
  return {
    ...catalogInfo, uiPrefix: `${normPath(uiDir)}/`,
    mainServiceRoots: parseServiceList(svcText, "ALL_SERVICE_FEATURES"),
    desktopServiceRoots: parseServiceList(svcText, "DESKTOP_WIDGETS_SERVICE_FEATURES"),
    settingsServiceRoots: parseServiceList(svcText, "SETTINGS_SERVICE_FEATURES"),
    settingsRunnerRoots: parseSettingsRunnerRoots(settingsManifestText),
    pureUtilDeps: collectPureUtilFiles(uiDir), iconsBySourceFile, usedIconFiles, namespaceLucideFiles,
  };
}
