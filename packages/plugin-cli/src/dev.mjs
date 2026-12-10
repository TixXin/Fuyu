import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, watch, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, relative, resolve } from "node:path";
import { build, readManifest, realPath } from "./build.mjs";
import { SOURCE_DIR } from "./entries.mjs";
import { removeInstalledFromYml, stripEntryBlock } from "./installer.mjs";

const MAX_HASH_BYTES = 2 * 1024 * 1024;
const SKIP_DIRS = new Set(["node_modules", ".git", "dist", "build"]);

function hashFile(hash, root, file) {
  try {
    const info = statSync(file);
    if (!info.isFile()) return;
    const rel = relative(root, file).replace(/\\/g, "/");
    hash.update(`${rel}\0${info.size}\0`);
    if (info.size <= MAX_HASH_BYTES) {
      hash.update(readFileSync(file));
    } else {
      hash.update(String(info.mtimeMs));
    }
    hash.update("\0");
  } catch {
    return;
  }
}

function hashTree(hash, root, dir) {
  let entries;
  try {
    entries = readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name));
  } catch {
    return;
  }
  for (const entry of entries) {
    if (SKIP_DIRS.has(entry.name)) continue;
    const full = join(dir, entry.name);
    if (entry.isDirectory()) {
      hashTree(hash, root, full);
    } else if (entry.isFile()) {
      hashFile(hash, root, full);
    }
  }
}

export function snapshotPluginSources(root) {
  const hash = createHash("sha1");
  hashFile(hash, root, join(root, "package.json"));
  for (const folder of [SOURCE_DIR, "assets", "screenshots"]) {
    const dir = join(root, folder);
    if (existsSync(dir)) hashTree(hash, root, dir);
  }
  return hash.digest("hex");
}

export const DEV_DIR_ENV = "FUYU_PLUGINS_V3_DIR";

export function defaultDataDir(home = homedir()) {
  return join(home, ".fuyu", "plugins-v3");
}

function escapeYaml(text) {
  return JSON.stringify(String(text));
}

export function registerDevEntry(ymlFile, id, devOutDir, { disabled = false, slowMs = null } = {}) {
  mkdirSync(dirname(ymlFile), { recursive: true });
  const raw = existsSync(ymlFile) ? readFileSync(ymlFile, "utf8").replace(/\r\n/g, "\n") : "";
  const trimmed = raw.trim();
  const baseLines = !trimmed || trimmed === "[]"
    ? []
    : stripEntryBlock(raw.split("\n"), id).filter((line, idx, arr) => !(idx === arr.length - 1 && line === ""));
  const entryLines = [
    `- id: ${escapeYaml(id)}`,
    `  source: dev`,
    `  path: ${escapeYaml(devOutDir)}`,
    ...(disabled ? ["  disabled: true"] : []),
    ...(Number.isInteger(slowMs) ? [`  slowMs: ${slowMs}`] : []),
  ];
  const next = [...baseLines, ...entryLines].join("\n") + "\n";
  writeFileSync(ymlFile, next, "utf8");
  return ymlFile;
}

export function unregisterDevEntry(ymlFile, id) {
  return removeInstalledFromYml(ymlFile, id);
}

export async function dev(dir, options = {}) {
  const root = realPath(resolve(dir));
  const dataDir = resolve(options.dataDir ?? process.env[DEV_DIR_ENV] ?? defaultDataDir());
  const ymlFile = join(dataDir, options.configFile ?? "plugins.yml");

  if (options.cleanOnly) {
    const pkg = readManifest(root);
    const id = String(pkg.name ?? "");
    unregisterDevEntry(ymlFile, id);
    return { id, ymlFile, cleaned: true, result: null, close: async () => {} };
  }

  const buildOpts = {
    ...options,
    allowExperimental: true,
    sourceMap: true,
    outDir: options.outDir,
  };
  let latest = await build(root, buildOpts);
  registerDevEntry(ymlFile, latest.manifest.name, latest.outDir, { slowMs: options.slowMs ?? null });

  if (options.once) {
    return {
      id: latest.manifest.name,
      ymlFile,
      cleaned: false,
      result: latest,
      rebuild: async () => {
        latest = await build(root, buildOpts);
        return latest;
      },
      close: async ({ clean = false } = {}) => {
        if (clean) unregisterDevEntry(ymlFile, latest.manifest.name);
      },
    };
  }

  const watchers = [];
  let timer = null;
  let closed = false;
  let building = false;
  let pending = false;
  let lastFailed = false;
  let lastFingerprint = snapshotPluginSources(root);
  const debounceMs = typeof options.debounceMs === "number" ? options.debounceMs : 120;

  const runRebuild = async (force = false) => {
    if (closed) return;
    if (building) {
      pending = true;
      return;
    }
    const nextFingerprint = snapshotPluginSources(root);
    if (!force && !lastFailed && nextFingerprint === lastFingerprint) return;
    building = true;
    lastFingerprint = nextFingerprint;
    try {
      latest = await build(root, buildOpts);
      lastFailed = false;
      options.onRebuild?.(latest);
    } catch (error) {
      lastFailed = true;
      options.onError?.(error);
    } finally {
      building = false;
      if (pending && !closed) {
        pending = false;
        void runRebuild(false);
      }
    }
  };

  const triggerRebuild = () => {
    if (closed) return;
    clearTimeout(timer);
    timer = setTimeout(() => {
      void runRebuild(false);
    }, debounceMs);
  };

  const watchDir = (dir) => {
    if (!existsSync(dir)) return;
    try {
      watchers.push(watch(dir, { recursive: true }, () => triggerRebuild()));
    } catch {
      watchers.push(watch(dir, () => triggerRebuild()));
    }
  };

  watchDir(join(root, SOURCE_DIR));
  watchDir(join(root, "assets"));
  watchers.push(
    watch(root, (_event, filename) => {
      if (!filename || filename === "package.json") triggerRebuild();
    }),
  );

  return {
    id: latest.manifest.name,
    ymlFile,
    cleaned: false,
    get result() {
      return latest;
    },
    rebuild: async () => {
      lastFingerprint = snapshotPluginSources(root);
      latest = await build(root, buildOpts);
      lastFailed = false;
      options.onRebuild?.(latest);
      return latest;
    },
    close: async ({ clean = false } = {}) => {
      if (closed) return;
      closed = true;
      clearTimeout(timer);
      for (const watcher of watchers) watcher.close();
      if (clean) unregisterDevEntry(ymlFile, latest.manifest.name);
    },
  };
}
