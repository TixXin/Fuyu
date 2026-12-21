import { createHash } from "node:crypto";
import { existsSync, lstatSync, readdirSync, readFileSync, realpathSync } from "node:fs";
import { isAbsolute, join, relative } from "node:path";
import { writeFileAtomicSync } from "./atomic-write.mjs";
import { DATA_DIR, dataDirOf } from "./data.mjs";
import { scalarsOf, splitYamlBlocks } from "./switch-recovery.mjs";

const KEYBINDINGS_FILE = "keybindings.json";
const CONFIG_FILE = "config.json";
const STORAGE_FILE = "storage.json";
const PACKAGES_DIR = "packages";

export const MIGRATION_STATE_FILE = "builtin-migration.json";
export const MIGRATION_STATE_VERSION = 1;

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

function sha256Buffer(buf) {
  return createHash("sha256").update(buf).digest("hex");
}

function insideDir(root, candidate) {
  const rel = relative(root, candidate);
  return Boolean(rel) && !rel.startsWith("..") && !isAbsolute(rel);
}

export function readMigrationState(dir) {
  const file = join(dir, MIGRATION_STATE_FILE);
  try {
    const parsed = JSON.parse(readFileSync(file, "utf8"));
    if (parsed?.version !== MIGRATION_STATE_VERSION || !isObject(parsed.entries)) {
      return { version: MIGRATION_STATE_VERSION, entries: {} };
    }
    const clean = {};
    for (const [oldId, item] of Object.entries(parsed.entries)) {
      if (isObject(item) && typeof item.target === "string") clean[oldId] = { ...item };
    }
    return { version: MIGRATION_STATE_VERSION, entries: clean };
  } catch {
    return { version: MIGRATION_STATE_VERSION, entries: {} };
  }
}

export function writeMigrationState(dir, state) {
  const payload = {
    version: MIGRATION_STATE_VERSION,
    entries: isObject(state?.entries) ? state.entries : {},
  };
  writeFileAtomicSync(join(dir, MIGRATION_STATE_FILE), `${JSON.stringify(payload, null, 2)}\n`);
  return payload;
}

export function inspectTargetPackage(dir, targetId) {
  let pkgDir;
  try {
    pkgDir = dataDirOf(join(dir, PACKAGES_DIR), targetId);
  } catch (error) {
    return { installed: false, valid: false, version: null, reason: String(error?.message ?? error) };
  }
  if (!existsSync(pkgDir)) {
    return { installed: false, valid: false, version: null, reason: null };
  }
  let realRoot;
  try {
    const st = lstatSync(pkgDir);
    if (st.isSymbolicLink() || !st.isDirectory()) {
      return { installed: true, valid: false, version: null, reason: `${targetId} package folder is not a real directory` };
    }
    realRoot = realpathSync(pkgDir);
  } catch (error) {
    return { installed: true, valid: false, version: null, reason: String(error?.message ?? error) };
  }
  const pkgFile = join(realRoot, "package.json");
  if (!existsSync(pkgFile)) {
    return { installed: true, valid: false, version: null, reason: `missing package.json in ${targetId}` };
  }
  let pkg;
  try {
    pkg = JSON.parse(readFileSync(pkgFile, "utf8"));
  } catch (error) {
    return { installed: true, valid: false, version: null, reason: `invalid package.json in ${targetId}: ${error?.message ?? error}` };
  }
  if (!isObject(pkg) || pkg.name !== targetId || typeof pkg.version !== "string" || !pkg.version.trim()) {
    return { installed: true, valid: false, version: typeof pkg?.version === "string" ? pkg.version : null, reason: `package.json identity mismatch for ${targetId}` };
  }
  const app = isObject(pkg.fuyu) ? pkg.fuyu : isObject(pkg.cordis) ? pkg.cordis : {};
  const entryPaths = [];
  if (typeof app.host === "string") entryPaths.push(["host", app.host]);
  if (isObject(app.client)) {
    for (const [win, rel] of Object.entries(app.client)) {
      if (typeof rel === "string") entryPaths.push([`client.${win}`, rel]);
    }
  }
  for (const [field, relPath] of entryPaths) {
    if (!relPath || relPath.includes("\\") || relPath.startsWith("/") || relPath.split("/").some((p) => !p || p === "." || p === "..")) {
      return { installed: true, valid: false, version: pkg.version, reason: `unsafe ${field} path ${relPath}` };
    }
    const candidate = join(realRoot, ...relPath.split("/"));
    try {
      const lst = lstatSync(candidate);
      if (lst.isSymbolicLink() || !lst.isFile()) {
        return { installed: true, valid: false, version: pkg.version, reason: `${field} (${relPath}) is not a regular file` };
      }
      const resolved = realpathSync(candidate);
      if (!insideDir(realRoot, resolved)) {
        return { installed: true, valid: false, version: pkg.version, reason: `${field} (${relPath}) escapes package root` };
      }
    } catch {
      return { installed: true, valid: false, version: pkg.version, reason: `missing ${field} file (${relPath})` };
    }
  }
  return { installed: true, valid: true, version: pkg.version, root: realRoot, reason: null };
}

export function verifyDataTree(srcDir) {
  if (!existsSync(srcDir)) return { ok: true, files: [] };
  const files = [];
  const walk = (current, relPrefix) => {
    let lst;
    try {
      lst = lstatSync(current);
    } catch (error) {
      throw new Error(`could not stat ${current}: ${error?.message ?? error}`);
    }
    if (lst.isSymbolicLink()) throw new Error(`refusing symbolic link in plugin data directory: ${current}`);
    if (!lst.isDirectory()) throw new Error(`expected directory at ${current}`);
    for (const entry of readdirSync(current, { withFileTypes: true })) {
      if (entry.name.endsWith(".tmp")) continue;
      const full = join(current, entry.name);
      const rel = relPrefix ? `${relPrefix}/${entry.name}` : entry.name;
      const itemStat = lstatSync(full);
      if (itemStat.isSymbolicLink()) throw new Error(`refusing symbolic link in plugin data: ${rel}`);
      if (itemStat.isDirectory()) {
        walk(full, rel);
      } else if (itemStat.isFile()) {
        const bytes = readFileSync(full);
        if (rel === CONFIG_FILE || rel === STORAGE_FILE) {
          const parsed = JSON.parse(bytes.toString("utf8"));
          if (!isObject(parsed)) throw new Error(`${rel} must contain a JSON object`);
        }
        files.push({ rel, bytes, size: bytes.length, sha256: sha256Buffer(bytes) });
      }
    }
  };
  try {
    walk(srcDir, "");
    return { ok: true, files };
  } catch (error) {
    return { ok: false, files: [], reason: String(error?.message ?? error) };
  }
}

export function copyAndVerifyDataTree(dataRoot, oldId, targetId, { seedConfig = null } = {}) {
  const srcDir = dataDirOf(dataRoot, oldId);
  const dstDir = dataDirOf(dataRoot, targetId);
  const checked = verifyDataTree(srcDir);
  if (!checked.ok) return { ok: false, copied: 0, reason: checked.reason };
  let copied = 0;
  try {
    for (const item of checked.files) {
      const dstFile = join(dstDir, ...item.rel.split("/"));
      if (existsSync(dstFile)) continue;
      writeFileAtomicSync(dstFile, item.bytes);
      const verifyBytes = readFileSync(dstFile);
      if (verifyBytes.length !== item.size || sha256Buffer(verifyBytes) !== item.sha256) {
        return { ok: false, copied, reason: `checksum mismatch after copying ${item.rel}` };
      }
      copied += 1;
    }
    const cleanSeed = scalarsOf(seedConfig);
    const dstConfig = join(dstDir, CONFIG_FILE);
    if (Object.keys(cleanSeed).length > 0 && !existsSync(dstConfig)) {
      const encoded = `${JSON.stringify(cleanSeed, null, 2)}\n`;
      writeFileAtomicSync(dstConfig, encoded);
      const parsed = JSON.parse(readFileSync(dstConfig, "utf8"));
      if (!isObject(parsed)) return { ok: false, copied, reason: "could not verify migrated config.json" };
    }
    return { ok: true, copied, reason: null };
  } catch (error) {
    return { ok: false, copied, reason: String(error?.message ?? error) };
  }
}

function unquoteScalar(raw) {
  const trimmed = raw.replace(/(?:^| )#.*$/, "").trim();
  if (!trimmed) return "";
  if ((trimmed.startsWith('"') && trimmed.endsWith('"')) || (trimmed.startsWith("'") && trimmed.endsWith("'"))) {
    if (trimmed.startsWith('"')) {
      try {
        return JSON.parse(trimmed);
      } catch {
        return trimmed.slice(1, -1);
      }
    }
    return trimmed.slice(1, -1);
  }
  if (/^(?:true|True|TRUE)$/.test(trimmed)) return true;
  if (/^(?:false|False|FALSE)$/.test(trimmed)) return false;
  if (/^-?(?:0|[1-9]\d*)(?:\.\d+)?$/.test(trimmed)) return Number(trimmed);
  return trimmed;
}

function parseBlockFields(lines) {
  const top = {};
  const config = {};
  let inConfig = false;
  for (const line of lines) {
    const topMatch = /^(?:- |  )([A-Za-z0-9_-]+):(?:\s*(.*))?$/.exec(line);
    if (topMatch) {
      const [, key, rest = ""] = topMatch;
      inConfig = key === "config" && rest.trim() === "";
      if (!inConfig) top[key] = unquoteScalar(rest);
      continue;
    }
    if (inConfig) {
      const cfgMatch = /^    ([A-Za-z0-9_.-]+):\s*(.+)$/.exec(line);
      if (cfgMatch) config[cfgMatch[1]] = unquoteScalar(cfgMatch[2]);
      else if (line.trim() && !line.trim().startsWith("#")) inConfig = false;
    }
  }
  return { top, config };
}

export function readYamlMigrationInfo(ymlFile, oldId, targetId) {
  let raw = "";
  try {
    raw = readFileSync(ymlFile, "utf8");
  } catch (error) {
    if (error?.code === "ENOENT") return { intact: true, raw: "", old: null, target: null };
    return { intact: false, raw: "", old: null, target: null };
  }
  const trimmed = raw.trim();
  if (!trimmed || trimmed === "[]") return { intact: true, raw, old: null, target: null };
  if (trimmed.startsWith("[")) {
    try {
      const arr = JSON.parse(raw);
      if (!Array.isArray(arr)) return { intact: false, raw, old: null, target: null };
      const oldEntry = arr.find((item) => isObject(item) && item.id === oldId) ?? null;
      const targetEntry = arr.find((item) => isObject(item) && item.id === targetId) ?? null;
      return {
        intact: true,
        isJson: true,
        raw,
        old: oldEntry ? { disabled: oldEntry.disabled === true, config: scalarsOf(oldEntry.config) } : null,
        target: targetEntry ? {
          source: targetEntry.source ?? null,
          official: targetEntry.official === true,
          verified: targetEntry.verified === true,
          unreviewed: targetEntry.unreviewed === true,
          trusted: targetEntry.trusted === true,
          disabled: targetEntry.disabled === true,
        } : null,
      };
    } catch {
      return { intact: false, raw, old: null, target: null };
    }
  }
  const split = splitYamlBlocks(raw);
  if (!split) return { intact: false, raw, old: null, target: null };
  let old = null;
  let target = null;
  for (const block of split.blocks) {
    const parsed = parseBlockFields(block.lines);
    if (parsed.top.id === oldId) {
      old = { disabled: parsed.top.disabled === true, config: scalarsOf(parsed.config), lines: [...block.lines] };
    } else if (parsed.top.id === targetId) {
      target = {
        source: typeof parsed.top.source === "string" ? parsed.top.source : null,
        official: parsed.top.official === true,
        verified: parsed.top.verified === true,
        unreviewed: parsed.top.unreviewed === true,
        trusted: parsed.top.trusted === true,
        disabled: parsed.top.disabled === true,
      };
    }
  }
  return { intact: true, isJson: false, raw, old, target };
}

export function ensureTargetInPluginsYml(ymlFile, info, { targetId, disabled = false }) {
  if (!info.intact) return false;
  if (info.target) return true;
  if (info.isJson) {
    const arr = info.raw.trim() ? JSON.parse(info.raw) : [];
    arr.push({
      id: targetId,
      source: "market",
      official: true,
      ...(disabled ? { disabled: true } : {}),
    });
    writeFileAtomicSync(ymlFile, `${JSON.stringify(arr, null, 2)}\n`);
    return true;
  }
  const eol = info.raw.includes("\r\n") ? "\r\n" : "\n";
  const baseLines = info.raw
    .split(/\r?\n/)
    .filter((line, idx, all) => !(line.trim() === "[]" && all.every((l) => !l.trim() || l.trim() === "[]" || l.trim().startsWith("#"))));
  while (baseLines.length > 0 && baseLines[baseLines.length - 1] === "") baseLines.pop();
  const block = [
    `- id: ${JSON.stringify(targetId)}`,
    "  source: market",
    "  official: true",
    ...(disabled ? ["  disabled: true"] : []),
  ];
  const nextText = [...baseLines, ...block].join(eol) + eol;
  writeFileAtomicSync(ymlFile, nextText);
  return true;
}

export function migrateKeybindings(dir, oldId, targetId, legacyShortcuts = null) {
  const file = join(dir, KEYBINDINGS_FILE);
  let current = {};
  if (existsSync(file)) {
    try {
      const parsed = JSON.parse(readFileSync(file, "utf8"));
      if (isObject(parsed)) current = parsed;
    } catch {
      return false;
    }
  }
  const fromOld = isObject(current[oldId]) ? current[oldId] : {};
  const fromLegacy = isObject(legacyShortcuts) ? legacyShortcuts : {};
  const mergedSource = { ...fromLegacy, ...fromOld };
  const sourceEntries = Object.entries(mergedSource).filter(([, val]) => typeof val === "string" && val.trim() !== "");
  if (sourceEntries.length === 0) return false;
  const existingTarget = isObject(current[targetId]) ? { ...current[targetId] } : {};
  let changed = false;
  for (const [cmd, shortcut] of sourceEntries) {
    if (!Object.hasOwn(existingTarget, cmd)) {
      existingTarget[cmd] = shortcut;
      changed = true;
    }
  }
  if (!changed) return false;
  const next = { ...current, [targetId]: existingTarget };
  writeFileAtomicSync(file, `${JSON.stringify(next, null, 2)}\n`);
  return true;
}

export function resolveDataRoot(dir, dataDir = null) {
  return dataDir ?? join(dir, DATA_DIR);
}
