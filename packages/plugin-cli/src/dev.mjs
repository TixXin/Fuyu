import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, watch, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, isAbsolute, join, relative, resolve } from "node:path";
import { build, readManifest, realPath } from "./build.mjs";
import { devEntryOf } from "./data/inspect.mjs";
import { SOURCE_DIR } from "./entries.mjs";
import { removeInstalledFromYml, stripEntryBlock } from "./installer.mjs";
import { parseManifestText } from "./manifest-text.mjs";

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

function configPathOf(root) {
  try {
    const pkg = parseManifestText(readFileSync(join(root, "package.json"), "utf8"));
    const config = pkg?.fuyu?.config;
    if (typeof config !== "string" || !config || config.startsWith("dist/")) return null;
    const full = resolve(root, config);
    const rel = relative(root, full).replace(/\\/g, "/");
    if (!rel || rel.startsWith("..") || isAbsolute(rel)) return null;
    const top = rel.split("/")[0];
    if (SKIP_DIRS.has(top)) return null;
    return { rel, top, full };
  } catch {
    return null;
  }
}

export function snapshotPluginSources(root) {
  const hash = createHash("sha1");
  hashFile(hash, root, join(root, "package.json"));
  const configFile = configPathOf(root);
  if (configFile) hashFile(hash, root, configFile.full);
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
  return devEntryOf(ymlFile, id)?.source === "dev" && removeInstalledFromYml(ymlFile, id);
}

export async function dev(dir, options = {}) {
  const root = realPath(resolve(dir));
  const dataDir = resolve(options.dataDir ?? process.env[DEV_DIR_ENV] ?? defaultDataDir());
  const ymlFile = join(dataDir, options.configFile ?? "plugins.yml");

  if (options.cleanOnly) {
    const pkg = readManifest(root);
    const id = String(pkg.name ?? "");
    return { id, ymlFile, cleaned: unregisterDevEntry(ymlFile, id), result: null, close: async () => {} };
  }

  const buildOpts = {
    ...options,
    allowExperimental: true,
    sourceMap: true,
    outDir: options.outDir,
  };
  let latest = await build(root, buildOpts);
  let currentId = latest.manifest.name;
  registerDevEntry(ymlFile, currentId, latest.outDir, { slowMs: options.slowMs ?? null });

  const syncRegistration = (next) => {
    if (next.manifest.name === currentId) return;
    const from = currentId;
    const to = next.manifest.name;
    unregisterDevEntry(ymlFile, from);
    registerDevEntry(ymlFile, to, next.outDir, { slowMs: options.slowMs ?? null });
    currentId = to;
    options.onRename?.({ from, to, ymlFile });
  };

  if (options.once) {
    return {
      get id() {
        return currentId;
      },
      ymlFile,
      cleaned: false,
      result: latest,
      rebuild: async () => {
        latest = await build(root, buildOpts);
        syncRegistration(latest);
        return latest;
      },
      close: async ({ clean = false } = {}) => {
        if (clean) unregisterDevEntry(ymlFile, currentId);
      },
    };
  }

  const watchers = [];
  const watchedDirs = new Set();
  let timer = null;
  let poller = null;
  let closed = false;
  let building = false;
  let pending = false;
  let lastFailed = false;
  let lastFingerprint = snapshotPluginSources(root);
  const debounceMs = typeof options.debounceMs === "number" ? options.debounceMs : 120;
  const pollMs = typeof options.pollMs === "number" ? options.pollMs : 500;
  const sameName = (a, b) => (process.platform === "win32" ? a.toLowerCase() === b.toLowerCase() : a === b);

  const attachWatcher = (watcher) => {
    watcher.on("error", () => {});
    watchers.push(watcher);
    return watcher;
  };

  const watchDir = (dir) => {
    const target = resolve(dir);
    if (watchedDirs.has(target) || !existsSync(target)) return;
    watchedDirs.add(target);
    try {
      attachWatcher(watch(target, { recursive: true }, () => triggerRebuild()));
    } catch {
      attachWatcher(watch(target, () => triggerRebuild()));
    }
  };

  const syncWatches = () => {
    watchDir(join(root, SOURCE_DIR));
    watchDir(join(root, "assets"));
    watchDir(join(root, "screenshots"));
    const configFile = configPathOf(root);
    if (!configFile) return;
    const folder = dirname(configFile.full);
    if (folder !== root) watchDir(folder);
  };

  const runRebuild = async (force = false) => {
    if (closed) return;
    if (building) {
      pending = true;
      return;
    }
    syncWatches();
    const nextFingerprint = snapshotPluginSources(root);
    if (!force && !lastFailed && nextFingerprint === lastFingerprint) return;
    building = true;
    lastFingerprint = nextFingerprint;
    try {
      latest = await build(root, buildOpts);
      syncRegistration(latest);
      syncWatches();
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
      timer = null;
      void runRebuild(false);
    }, debounceMs);
  };

  syncWatches();
  attachWatcher(
    watch(root, (_event, filename) => {
      if (!filename) {
        syncWatches();
        return triggerRebuild();
      }
      const name = String(filename);
      if (sameName(name, "package.json") || sameName(name, "assets") || sameName(name, "screenshots")) {
        syncWatches();
        return triggerRebuild();
      }
      const configFile = configPathOf(root);
      if (configFile && sameName(name, configFile.top)) {
        syncWatches();
        triggerRebuild();
      }
    }),
  );

  if (pollMs > 0) {
    poller = setInterval(() => {
      if (closed || building || timer) return;
      syncWatches();
      if (snapshotPluginSources(root) !== lastFingerprint) triggerRebuild();
    }, pollMs);
    poller.unref?.();
  }

  return {
    get id() {
      return currentId;
    },
    ymlFile,
    cleaned: false,
    get result() {
      return latest;
    },
    rebuild: async () => {
      lastFingerprint = snapshotPluginSources(root);
      latest = await build(root, buildOpts);
      syncRegistration(latest);
      syncWatches();
      lastFailed = false;
      options.onRebuild?.(latest);
      return latest;
    },
    close: async ({ clean = false } = {}) => {
      if (closed) return;
      closed = true;
      clearTimeout(timer);
      timer = null;
      clearInterval(poller);
      poller = null;
      for (const watcher of watchers) watcher.close();
      if (clean) unregisterDevEntry(ymlFile, currentId);
    },
  };
}
