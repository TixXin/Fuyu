import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { DESKTOP_UI_DIR } from "./app-dirs.mjs";

const ALLOWLIST_FILE = "shell-imports-allowlist.json";
const IMPORT = /(?:(?:import|export)\s[^'";]*?from\s*|import\s*\(\s*|import\s+)(['"])(\.{1,2}\/[^'"]+)\1/g;
const EXTENSIONS = ["", ".ts", ".tsx", ".mts", ".mjs", ".js", ".css", "/index.ts", "/index.tsx"];

function sourceFiles(dir, found = []) {
  if (!existsSync(dir)) return found;
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) sourceFiles(full, found);
    else if (/\.(tsx?|mts|mjs|js)$/.test(entry.name)) found.push(full);
  }
  return found;
}

function resolveImport(fromFile, specifier) {
  const base = resolve(dirname(fromFile), specifier);
  for (const extension of EXTENSIONS) {
    const candidate = base + extension;
    if (existsSync(candidate) && statSync(candidate).isFile()) return candidate;
  }
  return null;
}

function repoPath(root, fullPath) {
  return relative(root, fullPath).split(sep).join("/");
}

function featureDirOf(relPath) {
  return relPath.match(/^src\/desktop\/ui\/features\/([^/]+)\//)?.[1] ?? null;
}

function windowDirOf(relPath) {
  return relPath.match(/^src\/desktop\/ui\/windows\/([^/]+)\//)?.[1] ?? null;
}

export function scanShellImports(root, allowlist) {
  const uiDir = join(root, ...DESKTOP_UI_DIR.split("/"));
  const l0Features = new Set(allowlist.l0Features ?? []);
  const featureWindows = new Set(allowlist.featureWindows ?? []);
  const shellFiles = [];
  const mainEntry = join(uiDir, "main.tsx");
  if (existsSync(mainEntry)) shellFiles.push(mainEntry);
  shellFiles.push(...sourceFiles(join(uiDir, "features", "plugin-kernel")));
  for (const file of sourceFiles(join(uiDir, "windows"))) {
    const win = windowDirOf(repoPath(root, file));
    if (win && featureWindows.has(win)) continue;
    shellFiles.push(file);
  }

  const edges = new Set();
  for (const file of shellFiles) {
    const from = repoPath(root, file);
    const source = readFileSync(file, "utf8");
    for (const match of source.matchAll(IMPORT)) {
      const target = resolveImport(file, match[2]);
      if (!target) continue;
      const to = repoPath(root, target);
      const targetFeature = featureDirOf(to);
      if (!targetFeature || l0Features.has(targetFeature)) continue;
      edges.add(`${from} -> ${to}`);
    }
  }
  return [...edges].sort();
}

export function compareShellImports(found, allowlist) {
  const errors = [];
  const l0 = allowlist.l0Features ?? [];
  const legacy = allowlist.legacyEdges ?? [];
  const sortedL0 = [...new Set(l0)].sort();
  if (JSON.stringify(l0) !== JSON.stringify(sortedL0)) {
    errors.push(`${ALLOWLIST_FILE} 的 l0Features 必须按字典序排列且不能有重复项。`);
  }
  const sortedLegacy = [...new Set(legacy)].sort();
  if (JSON.stringify(legacy) !== JSON.stringify(sortedLegacy)) {
    errors.push(`${ALLOWLIST_FILE} 的 legacyEdges 必须按字典序排列且不能有重复项。`);
  }
  const allowedSet = new Set(legacy);
  const foundSet = new Set(found);
  for (const edge of found) {
    if (!allowedSet.has(edge)) {
      errors.push(`壳层目录禁止新增对非 L0 功能目录的静态 import：${edge}（请通过 plugin-kernel 插槽或贡献点注册）。`);
    }
  }
  for (const edge of legacy) {
    if (!foundSet.has(edge)) {
      errors.push(`${ALLOWLIST_FILE} 里的存量边已移除，请删掉：${edge}`);
    }
  }
  return errors;
}

export function check(root) {
  const allowlist = JSON.parse(readFileSync(join(root, "scripts", "check", ALLOWLIST_FILE), "utf8"));
  const found = scanShellImports(root, allowlist);
  return compareShellImports(found, allowlist);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
  const errors = check(root);
  for (const error of errors) console.error(`[check:shell-imports] ${error}`);
  if (errors.length > 0) process.exit(1);
  console.log("壳层 import 检查通过：L0 壳层没有新增对功能目录的静态引用");
}
