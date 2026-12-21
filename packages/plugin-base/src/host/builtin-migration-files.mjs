import { createHash } from "node:crypto";
import { closeSync, existsSync, lstatSync, openSync, readdirSync, readFileSync, readSync, realpathSync } from "node:fs";
import { isAbsolute, join, relative } from "node:path";
import { writeFileAtomicSync } from "./atomic-write.mjs";
import { DATA_DIR, dataDirOf } from "./data.mjs";
import { scalarsOf } from "./switch-recovery.mjs";

const KEYBINDINGS_FILE = "keybindings.json";
const CONFIG_FILE = "config.json";
const STORAGE_FILE = "storage.json";
const PACKAGES_DIR = "packages";

export const MIGRATION_STATE_FILE = "builtin-migration.json";
export const MIGRATION_STATE_VERSION = 1;

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

const HASH_CHUNK = 64 * 1024;
const generations = new Map();

function sha256Buffer(buf) {
  return createHash("sha256").update(buf).digest("hex");
}

function sha256File(file) {
  const hash = createHash("sha256");
  const chunk = Buffer.allocUnsafe(HASH_CHUNK);
  const fd = openSync(file, "r");
  let size = 0;
  try {
    for (let read = readSync(fd, chunk, 0, HASH_CHUNK, null); read > 0; read = readSync(fd, chunk, 0, HASH_CHUNK, null)) {
      hash.update(chunk.subarray(0, read));
      size += read;
    }
  } finally {
    closeSync(fd);
  }
  return { size, sha256: hash.digest("hex") };
}

export function migrationStateGeneration(dir) {
  return generations.get(dir) ?? 0;
}

function insideDir(root, candidate) {
  const rel = relative(root, candidate);
  return Boolean(rel) && !rel.startsWith("..") && !isAbsolute(rel);
}

export function readMigrationState(dir) {
  const file = join(dir, MIGRATION_STATE_FILE);
  const empty = (corrupt) => ({ version: MIGRATION_STATE_VERSION, entries: {}, ...(corrupt ? { corrupt } : {}) });
  let parsed;
  try {
    parsed = JSON.parse(readFileSync(file, "utf8"));
  } catch (error) {
    return error?.code === "ENOENT" ? empty(null) : empty(String(error?.message ?? error));
  }
  if (parsed?.version !== MIGRATION_STATE_VERSION || !isObject(parsed.entries)) return empty("unknown state format");
  const clean = {};
  for (const [oldId, item] of Object.entries(parsed.entries)) {
    if (isObject(item) && typeof item.target === "string") clean[oldId] = { ...item };
  }
  return { version: MIGRATION_STATE_VERSION, entries: clean };
}

export function writeMigrationState(dir, state) {
  const payload = {
    version: MIGRATION_STATE_VERSION,
    entries: isObject(state?.entries) ? state.entries : {},
  };
  writeFileAtomicSync(join(dir, MIGRATION_STATE_FILE), `${JSON.stringify(payload, null, 2)}\n`);
  generations.set(dir, migrationStateGeneration(dir) + 1);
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

function walkDataTree(srcDir, onFile) {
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
      if (itemStat.isDirectory()) walk(full, rel);
      else if (itemStat.isFile()) onFile(full, rel, itemStat);
    }
  };
  walk(srcDir, "");
}

export function dataFingerprint(srcDir) {
  if (!existsSync(srcDir)) return { ok: true, fingerprint: "missing" };
  let count = 0;
  let size = 0;
  let latest = 0;
  try {
    walkDataTree(srcDir, (_full, _rel, stat) => {
      count += 1;
      size += stat.size;
      latest = Math.max(latest, stat.mtimeMs);
    });
    return { ok: true, fingerprint: `${count}:${size}:${Math.floor(latest)}` };
  } catch (error) {
    return { ok: false, fingerprint: null, reason: String(error?.message ?? error) };
  }
}

export function verifyDataTree(srcDir) {
  if (!existsSync(srcDir)) return { ok: true, files: [] };
  const files = [];
  try {
    walkDataTree(srcDir, (full, rel) => {
      if (rel === CONFIG_FILE || rel === STORAGE_FILE) {
        const parsed = JSON.parse(readFileSync(full, "utf8"));
        if (!isObject(parsed)) throw new Error(`${rel} must contain a JSON object`);
      }
      files.push({ rel, full, ...sha256File(full) });
    });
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
      const bytes = readFileSync(item.full);
      if (bytes.length !== item.size || sha256Buffer(bytes) !== item.sha256) {
        return { ok: false, copied, reason: `${item.rel} changed while it was being copied` };
      }
      writeFileAtomicSync(dstFile, bytes);
      const written = sha256File(dstFile);
      if (written.size !== item.size || written.sha256 !== item.sha256) {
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
