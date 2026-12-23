import { existsSync, readdirSync, readFileSync } from "node:fs";
import path from "node:path";

const SPECIFIER = /\bfrom\s*["']([^"']+)["']|\bimport\s*["']([^"']+)["']|\bimport\(\s*["']([^"']+)["']\s*[,)]|@import\s+["']([^"']+)["']/g;
const EXTENSIONS = ["", ".ts", ".tsx", ".mjs", ".mts", ".js", ".jsx", ".cjs", ".cts", ".json", ".css", "/index.ts", "/index.tsx", "/index.mjs", "/index.js"];
const SOURCE = /\.(tsx?|jsx?|mjs|mts|cjs|cts|css)$/;
const IMPORTABLE = /\.(tsx?|jsx?|mjs|mts|cjs|cts|css|json|svg|png|jpe?g|webp|wav)$/;
const EXPORT_CONDITIONS = ["default", "import", "node"];
const PATH_LITERAL = /(["'`])((?:[\w.()@-]+\/)+[\w.()@-]+)\/?\1/g;
const FILE_LITERAL = /(["'`])([\w.()-]+\.(?:tsx?|jsx?|mjs|mts|cjs|cts|json|css))\1/g;
const CUSTOM_LOADER = /\b(?:transpileModule|runInNewContext|runInThisContext|vm\.Script|new\s+Script)\b|\bfrom\s*["']node:vm["']|\bimport\(\s*(?!["'])|\bpathToFileURL\b|\bnew\s+URL\([^)]*import\.meta\.url\)\.href\b/;
const STARTS_PROCESS = /\b(?:spawn|spawnSync|execFile|execFileSync|fork)\s*\(/;

export const rel = (root, file) => path.relative(root, file).split(path.sep).join("/");

export const isTestHelper = (relPath) => relPath.startsWith("tests/") || /^packages\/[^/]+\/test\//.test(relPath);

export function specifiers(text) {
  return [...text.matchAll(SPECIFIER)].map((match) => match.slice(1).find(Boolean)).filter(Boolean);
}

const exportTarget = (value) => (typeof value === "string" ? value : value && typeof value === "object" ? EXPORT_CONDITIONS.map((key) => exportTarget(value[key])).find(Boolean) ?? null : null);

export const pathLiterals = (text) => new Set([...text.matchAll(PATH_LITERAL)].map((match) => match[2]));

const fileLiterals = (text) => new Set([...text.matchAll(FILE_LITERAL)].map((match) => match[2]));

export function workspacePackages(root, read = (file) => readFileSync(file, "utf8"), exists = existsSync) {
  const packages = new Map();
  const dir = path.join(root, "packages");
  if (!exists(dir)) return packages;
  for (const name of readdirSync(dir)) {
    let manifest;
    try {
      manifest = JSON.parse(read(path.join(dir, name, "package.json")));
    } catch {
      continue;
    }
    if (!manifest?.name) continue;
    const raw = manifest.exports ?? manifest.main ?? "index.js";
    const exports = typeof raw === "object" && Object.keys(raw).every((key) => key.startsWith(".")) ? raw : { ".": raw };
    for (const [key, value] of Object.entries(exports)) {
      const target = exportTarget(value);
      if (target && !key.includes("*")) packages.set(key === "." ? manifest.name : `${manifest.name}/${key.slice(2)}`, path.join(dir, name, target));
    }
  }
  return packages;
}

function resolveCandidate(base, root, exists) {
  const relative = rel(root, base);
  if (!relative || relative.startsWith("..")) return null;
  for (const extension of EXTENSIONS) {
    const candidate = `${base}${extension}`;
    if (exists(candidate) && (extension || IMPORTABLE.test(candidate))) return candidate;
  }
  return null;
}

export function resolveImport(from, specifier, root, exists = existsSync, workspace = new Map()) {
  const bare = specifier.split("?")[0];
  const base = bare.startsWith("/") ? path.join(root, bare) : bare.startsWith(".") ? path.resolve(path.dirname(from), bare) : null;
  if (!base) {
    const target = workspace.get(bare);
    return target && exists(target) ? target : null;
  }
  for (const extension of EXTENSIONS) {
    const candidate = `${base}${extension}`;
    if (exists(candidate) && (extension || IMPORTABLE.test(candidate))) return candidate;
  }
  return null;
}

export function closure(entry, root, read = (file) => readFileSync(file, "utf8"), exists = existsSync, cache = new Map(), workspace = new Map()) {
  const seen = new Set();
  const queue = [entry];
  while (queue.length) {
    const file = queue.pop();
    if (seen.has(file)) continue;
    seen.add(file);
    if (!SOURCE.test(file)) continue;
    if (!cache.has(file)) {
      let text = "";
      try {
        text = read(file);
      } catch {
        text = "";
      }
      cache.set(file, specifiers(text).map((specifier) => resolveImport(file, specifier, root, exists, workspace)).filter(Boolean));
    }
    for (const next of cache.get(file)) if (!seen.has(next)) queue.push(next);
  }
  return new Set([...seen].map((file) => rel(root, file)));
}

export function testLiteralInfo(owner, text, root, exists = existsSync) {
  const rawPaths = [...pathLiterals(text)];
  const dirs = new Set();
  const dirBases = [];
  for (const literal of rawPaths) {
    const normalized = /^\.\.?\//.test(literal) ? rel(root, path.resolve(path.dirname(owner), literal)) : literal.replace(/^\/+|\/+$/g, "");
    dirs.add(normalized);
    if (normalized && !normalized.startsWith("..") && !IMPORTABLE.test(normalized) && exists(path.join(root, normalized))) dirBases.push(normalized);
  }
  const targets = [];
  if (CUSTOM_LOADER.test(text)) {
    const seen = new Set();
    const add = (candidate) => {
      if (candidate && !seen.has(candidate)) {
        seen.add(candidate);
        targets.push(candidate);
      }
    };
    for (const literal of rawPaths) {
      if (/^\.\.?\//.test(literal)) {
        add(resolveCandidate(path.resolve(path.dirname(owner), literal), root, exists));
        continue;
      }
      const direct = resolveCandidate(path.join(root, literal), root, exists);
      if (direct) {
        add(direct);
        continue;
      }
      for (const dir of dirBases) add(resolveCandidate(path.join(root, dir, literal), root, exists));
    }
    if (dirBases.length) {
      for (const name of fileLiterals(text)) {
        for (const dir of dirBases) add(resolveCandidate(path.join(root, dir, name), root, exists));
      }
    }
  } else if (STARTS_PROCESS.test(text)) {
    for (const literal of new Set(rawPaths)) {
      const base = /^\.\.?\//.test(literal) ? path.resolve(path.dirname(owner), literal) : path.join(root, literal);
      const script = resolveCandidate(base, root, exists);
      if (script && rel(root, script).startsWith("scripts/")) targets.push(script);
    }
  }
  return { dirs, targets };
}
