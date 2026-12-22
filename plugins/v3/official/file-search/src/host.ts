// eslint-disable-next-line fuyu/review-sensitive -- opens a result with the system file manager and starts Everything
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { esCandidates, findEverythingExe, resolveToolPaths, searchEverything, type CustomPaths } from "./everything.ts";
import { islandApi } from "./island-api.ts";
import {
  IDLE_INSTALL,
  METHODS,
  TOPICS,
  backendFor,
  emptyResult,
  normalizeQuery,
  normalizeSettings,
  openSpec,
  splitPath,
  type FileHit,
  type FileSearchSettings,
  type FileSearchState,
  type InstallState,
  type SearchResult,
} from "./model.ts";
import { scanRecentFiles } from "./recent.ts";
import { runLines } from "./runLines.ts";
import { searchSpotlight } from "./spotlight.ts";
import { SEARCH_LIMIT, SEARCH_TIMEOUT_MS as SOURCE_TIMEOUT_MS, SETTLE_MS, fileSearchSource, withSearchSources } from "./searchSource.ts";
import { installTools, wingetCandidates, type InstallTarget } from "./winget.ts";

export const name = "@fuyu/file-search";
export const inject = { clients: null, commands: null, island: { required: false }, settings: { required: false } };

const PAGE_ID = "@fuyu/file-search";
const CONFIG_FILE = "config.json";
const SEARCH_TIMEOUT_MS = 4000;
const REMEMBERED_PATHS = 500;
const START_WAIT_MS = 1500;
const RECENT_LIMIT = 8;
const LOCATE_TIMEOUT_MS = SOURCE_TIMEOUT_MS - SETTLE_MS;
const LOCATE_LIMIT = 200;
const DOWNLOAD_PAGE = "https://www.voidtools.com/downloads/";
const COMMAND_TITLE = { "zh-CN": "打开文件搜索", en: "Open File search" };
const DEFAULT_KEYBINDING = "Ctrl+Alt+F";
const INSTALL_OUTPUT_LINES = 20_000;

function detached(command: string, args: string[]): void {
  if (process.env.FUYU_FILE_SEARCH_DRY_RUN === "1") return;
  const child = spawn(command, args, { detached: true, stdio: "ignore", windowsHide: true });
  child.on("error", () => undefined);
  child.unref();
}

function readSettings(file: string): FileSearchSettings {
  try {
    return existsSync(file) ? normalizeSettings(JSON.parse(readFileSync(file, "utf8"))) : normalizeSettings(null);
  } catch {
    return normalizeSettings(null);
  }
}

let writeSeq = 0;

function saveSettings(dir: string, settings: FileSearchSettings): void {
  mkdirSync(dir, { recursive: true });
  const file = join(dir, CONFIG_FILE);
  const temp = `${file}.${Date.now()}.${++writeSeq}.tmp`;
  try {
    writeFileSync(temp, `${JSON.stringify(settings, null, 2)}\n`, "utf8");
    renameSync(temp, file);
  } catch (error) {
    try {
      rmSync(temp, { force: true });
    } catch {
      void 0;
    }
    throw error;
  }
}

export function apply(ctx: Context) {
  const platform = process.platform;
  const backend = backendFor(platform);
  // eslint-disable-next-line fuyu/review-sensitive -- recent files and search scopes are folders under the user's home
  const home = homedir();
  const known = new Map<string, FileHit>();
  const openedRecent: FileHit[] = [];
  let settings = readSettings(join(ctx.dataDir, CONFIG_FILE));
  let lastQuery = "";
  let install: InstallState = IDLE_INSTALL;
  let installing = false;
  const customPaths = (): CustomPaths => ({ everything: settings.everythingPath, es: settings.esPath });

  const lifecycle = (ctx as { lifecycle?: Context["lifecycle"] }).lifecycle;
  if (typeof lifecycle?.onResume === "function") {
    lifecycle.onResume((saved) => {
      if (!saved || typeof saved !== "object" || Array.isArray(saved)) return;
      const data = saved as { lastQuery?: unknown; openedRecent?: unknown };
      if (settings.rememberQuery && typeof data.lastQuery === "string") {
        lastQuery = normalizeQuery(data.lastQuery);
      }
      if (Array.isArray(data.openedRecent)) {
        const restored: FileHit[] = [];
        for (const item of data.openedRecent) {
          if (!item || typeof item !== "object" || Array.isArray(item)) continue;
          const raw = item as Record<string, unknown>;
          if (typeof raw.path !== "string" || typeof raw.name !== "string" || typeof raw.folder !== "string") continue;
          restored.push({ path: raw.path, name: raw.name, folder: raw.folder, ...(raw.isDir === true ? { isDir: true } : {}) });
          if (restored.length >= RECENT_LIMIT) break;
        }
        if (restored.length > 0) {
          openedRecent.splice(0, openedRecent.length, ...restored);
          rememberHits(restored);
        }
      }
    });
  }
  if (typeof lifecycle?.onSuspend === "function") {
    lifecycle.onSuspend(() => {
      const query = settings.rememberQuery ? lastQuery : "";
      if (!query && openedRecent.length === 0) return undefined;
      return {
        lastQuery: query,
        openedRecent: openedRecent.slice(0, RECENT_LIMIT).map((hit) => ({
          path: hit.path,
          name: hit.name,
          folder: hit.folder,
          ...(hit.isDir === true ? { isDir: true } : {}),
        })),
      };
    });
  }

  const schedule = (callback: () => void, ms: number) => {
    const dispose = ctx.setTimeout(callback, ms);
    return () => {
      dispose();
    };
  };

  function rememberHits(hits: readonly FileHit[]): void {
    for (const hit of hits) {
      known.delete(hit.path);
      known.set(hit.path, hit);
    }
    while (known.size > REMEMBERED_PATHS) {
      const oldest = known.keys().next().value;
      if (oldest === undefined) break;
      known.delete(oldest);
    }
  }

  function loadRecent(): FileHit[] {
    if (!settings.showRecent) return [];
    const scanned = scanRecentFiles(platform, home, RECENT_LIMIT);
    const merged: FileHit[] = [];
    const seen = new Set<string>();
    for (const hit of [...openedRecent, ...scanned]) {
      if (seen.has(hit.path)) continue;
      seen.add(hit.path);
      merged.push(hit);
      if (merged.length >= RECENT_LIMIT) break;
    }
    rememberHits(merged);
    return merged;
  }

  const snapshot = (): FileSearchState => ({
    settings,
    backend,
    recent: loadRecent(),
    lastQuery: settings.rememberQuery ? lastQuery : "",
    homeDir: home,
    at: Date.now(),
    paths: backend === "everything" ? resolveToolPaths(customPaths()) : null,
    install,
  });

  const publish = () => {
    try {
      ctx.clients.publish(TOPICS.state, snapshot());
    } catch {
      return;
    }
  };

  ctx.clients.handle(METHODS.getState, async () => snapshot());

  ctx.clients.handle(METHODS.recent, async () => loadRecent());

  ctx.clients.handle(METHODS.setSettings, async (params?: unknown) => {
    const next = normalizeSettings(params, settings);
    saveSettings(ctx.dataDir, next);
    settings = next;
    if (!settings.rememberQuery) lastQuery = "";
    publish();
    return snapshot();
  });

  async function find(query: string, timeoutMs: number, limit: number): Promise<SearchResult> {
    let result: SearchResult;
    if (backend === "everything") {
      result = await searchEverything(query, { timeoutMs, schedule }, undefined, limit, customPaths());
    } else if (backend === "spotlight") {
      result = await searchSpotlight(query, { timeoutMs, schedule }, { limit, scope: settings.macScope });
    } else {
      result = emptyResult(query, "none", "unsupported");
    }
    rememberHits(result.hits);
    return result;
  }

  async function locate(path: string): Promise<FileHit | null> {
    const { name: file, folder } = splitPath(path, platform);
    if (!file || !folder) return null;
    const run = { timeoutMs: LOCATE_TIMEOUT_MS, schedule };
    let hits: readonly FileHit[] = [];
    if (backend === "everything") hits = (await searchEverything(file, run, undefined, LOCATE_LIMIT, customPaths(), folder)).hits;
    else if (backend === "spotlight") hits = (await searchSpotlight(file, run, { limit: LOCATE_LIMIT, folder })).hits;
    const hit = hits.find((item) => item.path === path) ?? null;
    if (hit) rememberHits([hit]);
    return hit;
  }

  ctx.clients.handle(METHODS.search, async (params?: { query?: unknown }) => {
    const query = normalizeQuery(params?.query);
    if (settings.rememberQuery) lastQuery = query;
    return find(query, SEARCH_TIMEOUT_MS, settings.resultLimit);
  });

  ctx.clients.handle(METHODS.lastQuery, async () => (settings.rememberQuery ? lastQuery : ""));

  const openKnown = (reveal: boolean) => async (params?: { path?: unknown }) => {
    const target = typeof params?.path === "string" ? params.path : "";
    const hit = target ? known.get(target) : undefined;
    if (!target || !hit) throw new Error("unknown-path");
    const spec = openSpec(target, platform, reveal);
    if (!spec) throw new Error("unsupported");
    detached(spec.command, spec.args);
    const idx = openedRecent.findIndex((item) => item.path === target);
    if (idx >= 0) openedRecent.splice(idx, 1);
    openedRecent.unshift(hit);
    if (openedRecent.length > RECENT_LIMIT) openedRecent.length = RECENT_LIMIT;
    return true;
  };

  ctx.clients.handle(METHODS.open, openKnown(false));
  withSearchSources(ctx, (api) => api.register(
    fileSearchSource(
      async (text) => (await find(normalizeQuery(text), SOURCE_TIMEOUT_MS - SETTLE_MS - 100, SEARCH_LIMIT)).hits,
      (path) => openKnown(false)({ path }),
      () => new Promise<void>((resolve) => schedule(resolve, SETTLE_MS)),
      locate,
    ),
  ));
  ctx.clients.handle(METHODS.reveal, openKnown(true));

  async function startEverything(): Promise<boolean> {
    if (backend !== "everything") return false;
    const exe = findEverythingExe(undefined, settings.everythingPath);
    if (!exe) return false;
    detached(exe, ["-startup"]);
    await new Promise<void>((resolve) => schedule(resolve, START_WAIT_MS));
    return true;
  }

  ctx.clients.handle(METHODS.startEverything, startEverything);

  function missingTools(): InstallTarget[] {
    const everythingExe = findEverythingExe(undefined, settings.everythingPath);
    const hasEs = esCandidates(everythingExe, undefined, settings.esPath).length > 1;
    const targets: InstallTarget[] = [];
    if (!everythingExe) targets.push("everything");
    if (!hasEs) targets.push("es");
    return targets;
  }

  ctx.clients.handle(METHODS.install, async () => {
    if (backend !== "everything" || installing) return install;
    installing = true;
    void installTools({
      targets: missingTools(),
      winget: wingetCandidates(process.env),
      run: (command, args, timeoutMs) => runLines(command, args, { maxLines: INSTALL_OUTPUT_LINES, timeoutMs, schedule }),
      start: startEverything,
      emit: (next) => {
        install = next;
        publish();
      },
    })
      .catch(() => {
        install = { ...IDLE_INSTALL, phase: "failed", failure: "unknown", at: Date.now() };
        publish();
      })
      .finally(() => {
        installing = false;
      });
    return install;
  });

  ctx.clients.handle(METHODS.openDownload, async () => {
    const spec = openSpec(DOWNLOAD_PAGE, platform, false);
    if (!spec) return false;
    detached(spec.command, spec.args);
    return true;
  });

  const island = islandApi(ctx);
  if (island?.open) {
    const open = island.open.bind(island);
    ctx.commands.register("open", () => open(PAGE_ID), { title: COMMAND_TITLE, keybinding: DEFAULT_KEYBINDING });
  }
}
