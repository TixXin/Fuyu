import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";

const SHARED_ICON_DIRS = [
  "windows/desktop-widgets",
  "features/desktop-widgets",
  "components/ui",
  "components/controls",
  "components/jellyfish",
  "components/list",
  "components/window-crash",
  "components/quit-guard",
];

const SHARED_ICON_FILES = [
  "windows/island/custom-panels/useIslandWidgets.ts",
];

const SKIP_HEAVY_UI_FILE = /(?:Settings|Onboarding|Editor|Market|Picker|Modal|Dialog|Drawer)\.tsx$/;
const EXTS = ["", ".ts", "/index.ts"];

function collectLucideImports(filePath, target) {
  const text = readFileSync(filePath, "utf8");
  if (!text.includes("lucide-react")) return;
  for (const match of text.matchAll(/import\s*\{([^}]+)\}\s*from\s*["']lucide-react["']/g)) {
    for (const part of match[1].split(",")) {
      const name = part.replace(/^\s*type\s+/, "").trim().split(/\s+as\s+/)[0]?.trim();
      if (name) target.add(name);
    }
  }
}

function walkUiFiles(dir, onFile) {
  if (!existsSync(dir)) return;
  for (const ent of readdirSync(dir, { withFileTypes: true })) {
    if (ent.name === "dist" || ent.name === "node_modules") continue;
    const full = path.join(dir, ent.name);
    if (ent.isDirectory()) walkUiFiles(full, onFile);
    else if (/\.(?:ts|tsx)$/.test(ent.name)) onFile(full, ent.name);
  }
}

function mapLucideNamesToFiles(rootDir, names) {
  const files = new Set();
  for (const rel of [
    "node_modules/lucide-react/dist/esm/icons/index.mjs",
    "node_modules/lucide-react/dist/esm/lucide-react.mjs",
  ]) {
    const barrel = path.join(rootDir, rel);
    if (!existsSync(barrel)) continue;
    const text = readFileSync(barrel, "utf8");
    for (const match of text.matchAll(/export\s*\{[^}]*\bdefault\s+as\s+(\w+)[^}]*\}\s*from\s*['"]\.(?:\/icons)?\/([^'"]+)['"]/g)) {
      if (names.has(match[1])) files.add(match[2]);
    }
  }
  return files;
}

function resolveRelativeTs(fromFile, spec) {
  const cleanSpec = spec.split("?")[0];
  if (!cleanSpec.startsWith(".")) return null;
  const base = path.resolve(path.dirname(fromFile), cleanSpec);
  for (const ext of EXTS) {
    const cand = base + ext;
    if (existsSync(cand) && statSync(cand).isFile()) return cand.replace(/\\/g, "/");
  }
  return null;
}

export function analyzeLeafGroups(rootDir = process.cwd()) {
  const uiDir = path.join(rootDir, "src/desktop/ui");
  const featuresDir = path.join(uiDir, "features");
  const sharedIconNames = new Set();
  const allIconNames = new Set();

  for (const relDir of SHARED_ICON_DIRS) {
    walkUiFiles(path.join(uiDir, relDir), (full, name) => {
      if (!SKIP_HEAVY_UI_FILE.test(name)) collectLucideImports(full, sharedIconNames);
    });
  }
  for (const relFile of SHARED_ICON_FILES) {
    const full = path.join(uiDir, relFile);
    if (existsSync(full)) collectLucideImports(full, sharedIconNames);
  }

  const desktopReachableFeatures = new Set(["desktop-widgets", "plugin-kernel", "calendar", "timer", "todos"]);
  if (existsSync(featuresDir)) {
    for (const ent of readdirSync(featuresDir, { withFileTypes: true })) {
      if (!ent.isDirectory()) continue;
      for (const meta of ["widgets.ts", "page.ts"]) {
        const metaFile = path.join(featuresDir, ent.name, "plugin", meta);
        if (existsSync(metaFile)) {
          collectLucideImports(metaFile, sharedIconNames);
          if (meta === "widgets.ts") desktopReachableFeatures.add(ent.name);
        }
      }
    }
  }

  const pureTsCandidates = new Map();
  walkUiFiles(uiDir, (full, name) => {
    collectLucideImports(full, allIconNames);
    if (!name.endsWith(".ts")) return;
    const norm = full.replace(/\\/g, "/");
    const featMatch = /\/src\/desktop\/ui\/features\/([^/]+)\//.exec(norm);
    if (!featMatch || desktopReachableFeatures.has(featMatch[1])) return;
    if (/\/plugin\/(?:owner|islandState|services|tray|widgets|page)\.ts$/.test(norm)) return;
    const text = readFileSync(full, "utf8");
    if (Buffer.byteLength(text, "utf8") > 4500) return;

    const deps = [];
    let impure = false;
    for (const m of text.matchAll(/\bimport\s+(?:type\s+[^;]+|(?:[^"']*?from\s+)?["']([^"']+)["'])|\bimport\(\s*["']([^"']+)["']\s*\)/g)) {
      const spec = m[1] ?? m[2];
      if (!spec) continue;
      if (m[2]) { impure = true; break; }
      if (spec.startsWith(".")) {
        const resolved = resolveRelativeTs(full, spec);
        if (!resolved) { impure = true; break; }
        deps.push(resolved);
      } else if (!spec.startsWith("@tauri-apps/api")) {
        impure = true;
        break;
      }
    }
    if (!impure) pureTsCandidates.set(norm, deps);
  });

  let changed = true;
  while (changed) {
    changed = false;
    for (const [file, deps] of pureTsCandidates) {
      if (deps.some((d) => !pureTsCandidates.has(d))) {
        pureTsCandidates.delete(file);
        changed = true;
      }
    }
  }

  const otherIconNames = new Set([...allIconNames].filter((n) => !sharedIconNames.has(n)));
  return {
    sharedIconFiles: mapLucideNamesToFiles(rootDir, sharedIconNames),
    otherIconFiles: mapLucideNamesToFiles(rootDir, otherIconNames),
    nonDesktopPureTs: new Set(pureTsCandidates.keys()),
  };
}

export function createLeafChunker(rootDir = process.cwd()) {
  const groups = analyzeLeafGroups(rootDir);
  return function leafChunkFor(clean) {
    if (
      /\/node_modules\/lucide-react\/dist\/esm\/(?:createLucideIcon|Icon|context|defaultAttributes)\.mjs$/.test(clean) ||
      clean.includes("/node_modules/lucide-react/dist/esm/shared/")
    ) {
      return "lucide-shared-icons";
    }
    const iconMatch = /\/node_modules\/lucide-react\/dist\/esm\/icons\/([^/]+)$/.exec(clean);
    if (iconMatch) {
      if (groups.sharedIconFiles.has(iconMatch[1])) return "lucide-shared-icons";
      if (groups.otherIconFiles.has(iconMatch[1])) return "lucide-other-icons";
      return undefined;
    }
    if (
      /\/src\/desktop\/ui\/features\/[^/]+\/plugin\/owner\.ts$/.test(clean) ||
      (/\/src\/desktop\/ui\/features\/[^/]+\/plugin\/islandState\.ts$/.test(clean) &&
        !clean.includes("/peripheral-battery/") &&
        !clean.includes("/file-shelf/")) ||
      clean.includes("/src/desktop/ui/utils/") ||
      /\/src\/desktop\/ui\/lib\/(?:usePageHidden|useVisibilityInterval|theme\/useReducedMotion|theme\/useAccentColor|theme\/useResolvedTheme|theme\/motionTokens|theme\/layoutZoom)\.ts$/.test(clean)
    ) {
      return "ui-leaves";
    }
    if (groups.nonDesktopPureTs.has(clean.split("?")[0])) {
      return "island-leaves";
    }
    return undefined;
  };
}
