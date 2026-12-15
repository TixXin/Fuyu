import { existsSync, readdirSync, readFileSync } from "node:fs";
import path from "node:path";

const ISLAND_SLOT_FILES = ["island.tsx", "runners.tsx", "line.tsx", "side.tsx", "overlay.tsx"];
const SEPARATE_ISLAND_ROOTS = new Set(["media"]);
const PAGE_ONLY_SETTINGS_ROOTS = new Set(["actions", "ai-services", "file-shelf", "media", "sync"]);

const VIRTUAL_ISLAND_INDEX = "virtual:fuyu-island-bundles";
const VIRTUAL_ISLAND_DEFAULT = "virtual:fuyu-island-default";
const VIRTUAL_ISLAND_PREFIX = "virtual:fuyu-island-bundle/";
const VIRTUAL_SETTINGS_INDEX = "virtual:fuyu-settings-bundles";
const VIRTUAL_SETTINGS_DEFAULT = "virtual:fuyu-settings-default";
const VIRTUAL_SETTINGS_PREFIX = "virtual:fuyu-settings-bundle/";

const RESOLVED_ISLAND_INDEX = "\0fuyu-island-bundles-index";
const RESOLVED_ISLAND_DEFAULT = "\0fuyu-island-default-bundle";
const RESOLVED_ISLAND_PREFIX = "\0fuyu-island-bundle:";
const RESOLVED_SETTINGS_INDEX = "\0fuyu-settings-bundles-index";
const RESOLVED_SETTINGS_DEFAULT = "\0fuyu-settings-default-bundle";
const RESOLVED_SETTINGS_PREFIX = "\0fuyu-settings-bundle:";

const SHARED_LUCIDE_DIRS = [
  "windows/desktop-widgets",
  "features/desktop-widgets",
  "components/ui",
  "components/controls",
  "components/jellyfish",
  "components/list",
  "components/window-crash",
  "components/quit-guard",
];

const SHARED_LUCIDE_FILES = [
  "windows/island/custom-panels/useIslandWidgets.ts",
];

const ISLAND_ONLY_LUCIDE_DIRS = [
  "windows/island",
  "windows/side-dock",
];

const SKIP_ISLAND_LUCIDE_FILE = /(?:Settings|Onboarding|Editor|Market|Picker|Modal|Dialog|Drawer)\.tsx$/;

function toPosix(filePath) {
  return filePath.replace(/\\/g, "/");
}

function readDefaultOffRoots(root) {
  const catalogPath = path.join(root, "src/desktop/ui/features/builtins.json");
  if (!existsSync(catalogPath)) return new Set();
  const catalog = JSON.parse(readFileSync(catalogPath, "utf8"));
  return new Set(catalog.plugins.filter((plugin) => plugin.defaultOff).map((plugin) => plugin.root));
}

function listFeatureDirs(featuresRoot) {
  if (!existsSync(featuresRoot)) return [];
  return readdirSync(featuresRoot, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort();
}

function collectLucideNamesInFile(filePath, target) {
  const text = readFileSync(filePath, "utf8");
  if (!text.includes("lucide-react")) return;
  for (const match of text.matchAll(/import\s*\{([^}]+)\}\s*from\s*["']lucide-react["']/g)) {
    for (const part of match[1].split(",")) {
      const cleaned = part.replace(/^\s*type\s+/, "").trim();
      const name = cleaned.split(/\s+as\s+/)[0]?.trim();
      if (name) target.add(name);
    }
  }
}

function walkTsFiles(dir, onFile, shouldSkipDir) {
  if (!existsSync(dir)) return;
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === "dist" || entry.name === "node_modules") continue;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (shouldSkipDir && shouldSkipDir(full, entry.name)) continue;
      walkTsFiles(full, onFile, shouldSkipDir);
      continue;
    }
    if (!/\.(?:ts|tsx)$/.test(entry.name)) continue;
    onFile(full, entry.name);
  }
}

function mapLucideNamesToFiles(root, names) {
  const files = new Set();
  const iconsBarrel = path.join(root, "node_modules/lucide-react/dist/esm/icons/index.mjs");
  if (existsSync(iconsBarrel)) {
    const text = readFileSync(iconsBarrel, "utf8");
    for (const match of text.matchAll(/export\s*\{\s*default\s+as\s+(\w+)\s*\}\s*from\s*['"]\.\/([^'"]+)['"]/g)) {
      if (names.has(match[1])) files.add(match[2]);
    }
  }
  const mainBarrel = path.join(root, "node_modules/lucide-react/dist/esm/lucide-react.mjs");
  if (existsSync(mainBarrel)) {
    const text = readFileSync(mainBarrel, "utf8");
    for (const match of text.matchAll(/export\s*\{[^}]*\bdefault\s+as\s+(\w+)[^}]*\}\s*from\s*['"]\.\/icons\/([^'"]+)['"]/g)) {
      if (names.has(match[1])) files.add(match[2]);
    }
  }
  return files;
}

export function collectStartupLucideIconGroups(root = process.cwd()) {
  const uiRoot = path.join(root, "src/desktop/ui");
  const defaultOff = readDefaultOffRoots(root);
  const sharedNames = new Set();
  const islandNames = new Set();

  for (const relDir of SHARED_LUCIDE_DIRS) {
    walkTsFiles(path.join(uiRoot, relDir), (full, name) => {
      if (SKIP_ISLAND_LUCIDE_FILE.test(name)) return;
      collectLucideNamesInFile(full, sharedNames);
    });
  }

  for (const relFile of SHARED_LUCIDE_FILES) {
    const full = path.join(uiRoot, relFile);
    if (existsSync(full)) collectLucideNamesInFile(full, sharedNames);
  }

  for (const relDir of ISLAND_ONLY_LUCIDE_DIRS) {
    walkTsFiles(path.join(uiRoot, relDir), (full, name) => {
      if (SKIP_ISLAND_LUCIDE_FILE.test(name)) return;
      collectLucideNamesInFile(full, islandNames);
    });
  }

  const featuresRoot = path.join(uiRoot, "features");
  for (const feature of listFeatureDirs(featuresRoot)) {
    for (const metaFile of ["widgets.ts", "page.ts"]) {
      const metaPath = path.join(featuresRoot, feature, "plugin", metaFile);
      if (existsSync(metaPath)) collectLucideNamesInFile(metaPath, sharedNames);
    }
    if (defaultOff.has(feature) && feature !== "center-pattern") continue;
    if (SEPARATE_ISLAND_ROOTS.has(feature)) continue;
    if (!ISLAND_SLOT_FILES.some((file) => existsSync(path.join(featuresRoot, feature, "plugin", file)))) continue;
    walkTsFiles(path.join(featuresRoot, feature), (full, name) => {
      const rel = toPosix(path.relative(uiRoot, full));
      if (
        rel.endsWith("/plugin/settings.tsx") ||
        rel.endsWith("/plugin/onboarding.tsx") ||
        rel.endsWith("/plugin/layoutPreview.tsx") ||
        rel.endsWith("/plugin/widget.tsx") ||
        rel.endsWith("/plugin/widgets.ts") ||
        rel.endsWith("/plugin/page.ts") ||
        SKIP_ISLAND_LUCIDE_FILE.test(name)
      ) {
        return;
      }
      collectLucideNamesInFile(full, islandNames);
    });
  }

  for (const name of sharedNames) islandNames.delete(name);

  return {
    shared: mapLucideNamesToFiles(root, sharedNames),
    island: mapLucideNamesToFiles(root, islandNames),
  };
}

export function createManualChunks(root = process.cwd()) {
  const lucideGroups = collectStartupLucideIconGroups(root);
  return function manualChunks(id) {
    const clean = toPosix(id);
    if (
      clean.includes("/src/desktop/ui/i18n/sections/") &&
      !clean.includes("/src/desktop/ui/i18n/sections/settings/") &&
      !clean.endsWith("/src/desktop/ui/i18n/sections/onboarding.ts") &&
      !clean.endsWith("/src/desktop/ui/i18n/sections/screenshot.ts") &&
      !clean.endsWith("/src/desktop/ui/i18n/sections/common.ts")
    ) {
      return "i18n-core";
    }
    if (
      /\/node_modules\/lucide-react\/dist\/esm\/(?:createLucideIcon|Icon|context|defaultAttributes)\.mjs$/.test(clean) ||
      clean.includes("/node_modules/lucide-react/dist/esm/shared/")
    ) {
      return "lucide-shared-icons";
    }
    const iconMatch = /\/node_modules\/lucide-react\/dist\/esm\/icons\/([^/]+)$/.exec(clean);
    if (iconMatch) {
      if (lucideGroups.shared.has(iconMatch[1])) return "lucide-shared-icons";
      if (lucideGroups.island.has(iconMatch[1])) return "lucide-island-icons";
    }
    if (/\/src\/desktop\/ui\/features\/[^/]+\/plugin\/owner\.ts$/.test(clean)) {
      return "plugin-owners";
    }
    if (
      /\/src\/desktop\/ui\/features\/([^/]+)\/plugin\/islandState\.ts$/.test(clean) &&
      !clean.includes("/peripheral-battery/") &&
      !clean.includes("/file-shelf/")
    ) {
      return "plugin-island-state";
    }
    if (
      clean.includes("/src/desktop/ui/utils/") ||
      /\/src\/desktop\/ui\/lib\/(?:usePageHidden|useVisibilityInterval|theme\/useReducedMotion|theme\/useAccentColor|theme\/useResolvedTheme|theme\/motionTokens|theme\/layoutZoom)\.ts$/.test(
        clean,
      )
    ) {
      return "app-utils";
    }
    return undefined;
  };
}

export function pluginBundlesPlugin() {
  let root = process.cwd();

  const resolveState = () => {
    const featuresRoot = path.join(root, "src/desktop/ui/features");
    const defaultOff = readDefaultOffRoots(root);
    const isStaticDefaultIsland = (feature) =>
      (!defaultOff.has(feature) || feature === "center-pattern") && !SEPARATE_ISLAND_ROOTS.has(feature);
    const isGroupedDefaultSettings = (feature) =>
      !defaultOff.has(feature) && !PAGE_ONLY_SETTINGS_ROOTS.has(feature) && !SEPARATE_ISLAND_ROOTS.has(feature);
    const dirs = listFeatureDirs(featuresRoot);
    const islandRoots = dirs.filter((feature) =>
      ISLAND_SLOT_FILES.some((file) => existsSync(path.join(featuresRoot, feature, "plugin", file))),
    );
    const settingsRoots = dirs.filter((feature) =>
      existsSync(path.join(featuresRoot, feature, "plugin", "settings.tsx")),
    );
    return { featuresRoot, islandRoots, settingsRoots, isStaticDefaultIsland, isGroupedDefaultSettings };
  };

  return {
    name: "fuyu-plugin-bundles",
    configResolved(config) {
      root = config.root;
    },
    resolveId(source) {
      if (source === VIRTUAL_ISLAND_INDEX) return RESOLVED_ISLAND_INDEX;
      if (source === VIRTUAL_ISLAND_DEFAULT) return RESOLVED_ISLAND_DEFAULT;
      if (source.startsWith(VIRTUAL_ISLAND_PREFIX)) return RESOLVED_ISLAND_PREFIX + source.slice(VIRTUAL_ISLAND_PREFIX.length);
      if (source === VIRTUAL_SETTINGS_INDEX) return RESOLVED_SETTINGS_INDEX;
      if (source === VIRTUAL_SETTINGS_DEFAULT) return RESOLVED_SETTINGS_DEFAULT;
      if (source.startsWith(VIRTUAL_SETTINGS_PREFIX)) return RESOLVED_SETTINGS_PREFIX + source.slice(VIRTUAL_SETTINGS_PREFIX.length);
      return null;
    },
    load(id) {
      if (id === RESOLVED_ISLAND_INDEX) {
        const { islandRoots, isStaticDefaultIsland } = resolveState();
        const preloaded = islandRoots.filter(isStaticDefaultIsland);
        const lines = islandRoots.map((feature) => {
          const target = isStaticDefaultIsland(feature)
            ? VIRTUAL_ISLAND_DEFAULT
            : `${VIRTUAL_ISLAND_PREFIX}${feature}`;
          return `  ${JSON.stringify(`../../../features/${feature}/plugin/island.tsx`)}: () => import(${JSON.stringify(target)}),`;
        });
        return [
          `export const preloadedIslandRoots = ${JSON.stringify(preloaded)};`,
          "export const islandFeatureModules = {",
          ...lines,
          "};",
        ].join("\n");
      }
      if (id === RESOLVED_ISLAND_DEFAULT) {
        const { featuresRoot, islandRoots, isStaticDefaultIsland } = resolveState();
        const imports = [];
        for (const feature of islandRoots.filter(isStaticDefaultIsland)) {
          for (const file of ISLAND_SLOT_FILES) {
            const abs = path.join(featuresRoot, feature, "plugin", file);
            if (existsSync(abs)) imports.push(`import ${JSON.stringify(`/src/desktop/ui/features/${feature}/plugin/${file}`)};`);
          }
        }
        return `${imports.join("\n")}\nexport default true;`;
      }
      if (id.startsWith(RESOLVED_ISLAND_PREFIX)) {
        const { featuresRoot } = resolveState();
        const feature = id.slice(RESOLVED_ISLAND_PREFIX.length);
        const imports = [];
        for (const file of ISLAND_SLOT_FILES) {
          const abs = path.join(featuresRoot, feature, "plugin", file);
          if (existsSync(abs)) imports.push(`import ${JSON.stringify(`/src/desktop/ui/features/${feature}/plugin/${file}`)};`);
        }
        return `${imports.join("\n")}\nexport default true;`;
      }
      if (id === RESOLVED_SETTINGS_INDEX) {
        const { settingsRoots, isGroupedDefaultSettings } = resolveState();
        const lines = settingsRoots.map((feature) => {
          const target = isGroupedDefaultSettings(feature)
            ? VIRTUAL_SETTINGS_DEFAULT
            : `${VIRTUAL_SETTINGS_PREFIX}${feature}`;
          return `  ${JSON.stringify(`../../../features/${feature}/plugin/settings.tsx`)}: () => import(${JSON.stringify(target)}),`;
        });
        return ["export const settingsFeatureModules = {", ...lines, "};"].join("\n");
      }
      if (id === RESOLVED_SETTINGS_DEFAULT) {
        const { featuresRoot, settingsRoots, isGroupedDefaultSettings } = resolveState();
        const imports = settingsRoots
          .filter(isGroupedDefaultSettings)
          .map((feature) => `import ${JSON.stringify(`/src/desktop/ui/features/${feature}/plugin/settings.tsx`)};`);
        return `${imports.join("\n")}\nexport default true;`;
      }
      if (id.startsWith(RESOLVED_SETTINGS_PREFIX)) {
        const feature = id.slice(RESOLVED_SETTINGS_PREFIX.length);
        return `import ${JSON.stringify(`/src/desktop/ui/features/${feature}/plugin/settings.tsx`)};\nexport default true;`;
      }
      return null;
    },
  };
}
