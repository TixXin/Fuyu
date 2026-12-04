import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { isAlive } from "../devlog/inspect.mjs";
import { DEV_LOG_DIR, devLogFile, readDevLog } from "../devlog/read.mjs";

export const DIAGNOSIS_FILE = "diagnosis.json";
export const MARKET_INDEX = join("data", "updater", "index.v3.json");
const MISSING_CODES = new Set(["service-missing", "app-service-missing"]);

export function diagnosisFile(dataDir) {
  return join(dataDir, DEV_LOG_DIR, DIAGNOSIS_FILE);
}

function readJson(file) {
  try {
    return JSON.parse(readFileSync(file, "utf8"));
  } catch {
    return null;
  }
}

export function readLiveDiagnosis(dataDir, { alive = isAlive } = {}) {
  const snapshot = readJson(diagnosisFile(dataDir));
  if (!snapshot || !Array.isArray(snapshot.plugins)) return null;
  if (!Number.isInteger(snapshot.pid) || !alive(snapshot.pid)) return null;
  return snapshot;
}

export function lastLogged(dataDir, id) {
  const file = devLogFile(dataDir, id);
  if (!existsSync(file) && !existsSync(`${file}.old`)) return null;
  const records = readDevLog(file);
  const status = records.findLast((record) => record.kind === "status") ?? null;
  const diagnosis = records.findLast((record) => record.kind === "diagnosis" && (!status || record.at >= status.at)) ?? null;
  return { file, status, problems: diagnosis?.problems ?? [] };
}

export function marketProviders(dataDir, service) {
  const index = readJson(join(dataDir, MARKET_INDEX));
  if (!Array.isArray(index?.plugins)) return null;
  return index.plugins
    .filter((plugin) => Array.isArray(plugin?.versions) && plugin.versions.some((version) => Array.isArray(version?.manifest?.provides) && version.manifest.provides.includes(service)))
    .map((plugin) => String(plugin.name));
}

export function withMarket(diagnosis, dataDir) {
  return {
    ...diagnosis,
    problems: diagnosis.problems.map((problem) => {
      if (!MISSING_CODES.has(problem.code)) return problem;
      const market = marketProviders(dataDir, problem.service);
      return market === null ? problem : { ...problem, market };
    }),
  };
}
