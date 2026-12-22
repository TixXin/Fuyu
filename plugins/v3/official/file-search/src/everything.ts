import { existsSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { RESULT_LIMIT, emptyResult, esArgs, esTerms, toHits, type SearchResult, type ToolPath, type ToolPaths } from "./model.ts";
import { runLines, type RunOptions, type RunOutcome } from "./runLines.ts";

const EVERYTHING_DIRS = ["Everything", "Everything 1.5a", "Everything 1.5"];
const EVERYTHING_EXES = ["Everything.exe", "Everything64.exe"];
const ES_EXES = ["es.exe"];
const ES_PACKAGE_PREFIX = "voidtools.everything.cli";
const ES_NOT_RUNNING = 8;

export interface EverythingEnv {
  env: Record<string, string | undefined>;
  exists: (path: string) => boolean;
  list?: (dir: string) => string[];
}

export interface CustomPaths {
  everything: string;
  es: string;
}

export const NO_CUSTOM_PATHS: CustomPaths = { everything: "", es: "" };

function listDir(dir: string): string[] {
  try {
    return readdirSync(dir);
  } catch {
    return [];
  }
}

const defaultEnv: EverythingEnv = { env: process.env, exists: existsSync, list: listDir };

function programRoots(env: Record<string, string | undefined>): string[] {
  const roots = [env.ProgramFiles, env["ProgramFiles(x86)"], env.ProgramW6432];
  if (env.LOCALAPPDATA) roots.push(join(env.LOCALAPPDATA, "Programs"));
  return [...new Set(roots.filter((root): root is string => typeof root === "string" && root.length > 0))];
}

export function customExe(raw: string, names: readonly string[], host: EverythingEnv = defaultEnv): string | null {
  const path = raw.trim();
  if (!path) return null;
  if (/\.exe$/i.test(path)) return host.exists(path) ? path : null;
  for (const name of names) {
    const candidate = join(path, name);
    if (host.exists(candidate)) return candidate;
  }
  return null;
}

function autoEverythingExe(host: EverythingEnv): string | null {
  for (const root of programRoots(host.env)) {
    for (const dir of EVERYTHING_DIRS) {
      for (const exe of EVERYTHING_EXES) {
        const candidate = join(root, dir, exe);
        if (host.exists(candidate)) return candidate;
      }
    }
  }
  return null;
}

export function findEverythingExe(host: EverythingEnv = defaultEnv, custom = ""): string | null {
  return customExe(custom, EVERYTHING_EXES, host) ?? autoEverythingExe(host);
}

function wingetPackageEs(host: EverythingEnv): string[] {
  if (!host.env.LOCALAPPDATA || !host.list) return [];
  const root = join(host.env.LOCALAPPDATA, "Microsoft", "WinGet", "Packages");
  return host
    .list(root)
    .filter((name) => name.toLowerCase().startsWith(ES_PACKAGE_PREFIX))
    .sort()
    .map((name) => join(root, name, "es.exe"));
}

function autoEsPaths(everythingExe: string | null, host: EverythingEnv): string[] {
  const found: string[] = [];
  if (everythingExe) found.push(join(dirname(everythingExe), "es.exe"));
  if (host.env.LOCALAPPDATA) found.push(join(host.env.LOCALAPPDATA, "Microsoft", "WinGet", "Links", "es.exe"));
  found.push(...wingetPackageEs(host));
  return found.filter((path) => host.exists(path));
}

export function esCandidates(everythingExe: string | null, host: EverythingEnv = defaultEnv, custom = ""): string[] {
  const chosen = customExe(custom, ES_EXES, host);
  const found = autoEsPaths(everythingExe, host);
  return [...new Set([...(chosen ? [chosen] : []), ...found, "es.exe"])];
}

function toolPath(custom: string, chosen: string | null, auto: string | null): ToolPath {
  const wanted = custom.trim().length > 0;
  return { path: chosen ?? auto, custom: wanted && chosen !== null, customMissing: wanted && chosen === null };
}

export function resolveToolPaths(custom: CustomPaths = NO_CUSTOM_PATHS, host: EverythingEnv = defaultEnv): ToolPaths {
  const everythingCustom = customExe(custom.everything, EVERYTHING_EXES, host);
  const everythingExe = everythingCustom ?? autoEverythingExe(host);
  const esCustom = customExe(custom.es, ES_EXES, host);
  return {
    everything: toolPath(custom.everything, everythingCustom, everythingExe),
    es: toolPath(custom.es, esCustom, autoEsPaths(everythingExe, host)[0] ?? null),
  };
}

export function classifyEs(
  query: string,
  outcome: RunOutcome,
  everythingExe: string | null,
  limit: number = RESULT_LIMIT,
): SearchResult {
  const result = emptyResult(query, "everything");
  result.canStart = everythingExe !== null;
  if (outcome.missing) {
    result.status = everythingExe ? "no-es" : "no-everything";
    return result;
  }
  if (outcome.code === ES_NOT_RUNNING) {
    result.status = "not-running";
    return result;
  }
  if (outcome.timedOut && outcome.lines.length === 0) {
    result.status = "error";
    result.message = "timeout";
    return result;
  }
  if (outcome.code !== 0 && outcome.code !== null && !outcome.timedOut) {
    result.status = "error";
    result.message = outcome.stderr.trim() || `es.exe exit ${outcome.code}`;
    return result;
  }
  result.hits = toHits(outcome.lines, "win32", limit);
  result.truncated = outcome.truncated || outcome.lines.filter((line) => line.trim()).length > limit;
  return result;
}

export async function searchEverything(
  query: string,
  run: Omit<RunOptions, "maxLines">,
  host: EverythingEnv = defaultEnv,
  limit: number = RESULT_LIMIT,
  custom: CustomPaths = NO_CUSTOM_PATHS,
  folder = "",
): Promise<SearchResult> {
  if (esTerms(query).length === 0) return emptyResult(query, "everything");
  const everythingExe = findEverythingExe(host, custom.everything);
  let last: RunOutcome | null = null;
  for (const es of esCandidates(everythingExe, host, custom.es)) {
    last = await runLines(es, esArgs(query, limit, folder), { ...run, maxLines: limit + 1 });
    if (!last.missing) break;
  }
  return classifyEs(
    query,
    last ?? { lines: [], code: null, missing: true, timedOut: false, truncated: false, stderr: "" },
    everythingExe,
    limit,
  );
}
