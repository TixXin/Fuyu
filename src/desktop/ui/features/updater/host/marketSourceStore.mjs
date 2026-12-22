import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { emptyRevocations, openIndex } from "../../../../../../packages/plugin-market/src/index.mjs";
import { isSourceId } from "./marketSourceConfig.mjs";
import { INDEX_FILE, INDEX_SIG_FILE, isObject, marketError } from "./marketStore.mjs";

export const SOURCES_DIR = "sources";
export const SOURCE_STATE_FILE = "state.json";
export const PRIVATE_MARKET = Object.freeze({ officialScope: "", officialRepository: "" });

export function sourceDir(dataDir, id) {
  if (!isSourceId(id)) throw marketError("bad-params", "not a team source id");
  return join(dataDir, SOURCES_DIR, id);
}

export function readSourceState(dataDir, id) {
  const empty = { lastSerial: null, revocations: emptyRevocations(), updatedAt: null, lastError: null, revocationWarning: null, revocationWarningSince: null };
  try {
    const raw = JSON.parse(readFileSync(join(sourceDir(dataDir, id), SOURCE_STATE_FILE), "utf8"));
    return {
      lastSerial: Number.isSafeInteger(raw?.lastSerial) ? raw.lastSerial : null,
      revocations: isObject(raw?.revocations) && Array.isArray(raw.revocations.entries) ? raw.revocations : emptyRevocations(),
      updatedAt: typeof raw?.updatedAt === "number" ? raw.updatedAt : null,
      lastError: typeof raw?.lastError === "string" ? raw.lastError : null,
      revocationWarning: typeof raw?.revocationWarning === "string" ? raw.revocationWarning : null,
      revocationWarningSince: typeof raw?.revocationWarningSince === "number" ? raw.revocationWarningSince : null,
    };
  } catch {
    return empty;
  }
}

export function writeSourceState(dataDir, id, state) {
  const dir = sourceDir(dataDir, id);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, SOURCE_STATE_FILE), `${JSON.stringify(state, null, 2)}\n`, "utf8");
}

export function saveSourceIndex(dataDir, id, text, signature) {
  const dir = sourceDir(dataDir, id);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, INDEX_FILE), text, "utf8");
  writeFileSync(join(dir, INDEX_SIG_FILE), `${JSON.stringify(signature, null, 2)}\n`, "utf8");
}

export function dropSourceIndex(dataDir, id) {
  const dir = sourceDir(dataDir, id);
  rmSync(join(dir, INDEX_FILE), { force: true });
  rmSync(join(dir, INDEX_SIG_FILE), { force: true });
}

export function removeSourceFiles(dataDir, id) {
  rmSync(sourceDir(dataDir, id), { recursive: true, force: true });
}

export function readSourceIndex(dataDir, source, now) {
  const dir = sourceDir(dataDir, source.id);
  const indexPath = join(dir, INDEX_FILE);
  const sigPath = join(dir, INDEX_SIG_FILE);
  if (!existsSync(indexPath) || !existsSync(sigPath)) return { doc: null, error: null, cached: false };
  try {
    const text = readFileSync(indexPath, "utf8");
    const signature = JSON.parse(readFileSync(sigPath, "utf8"));
    const opened = openIndex({ text, signature, trust: source.trust, now, market: PRIVATE_MARKET });
    return opened.status === "ok" ? { doc: opened.doc, error: null, cached: true } : { doc: null, error: opened.reason ?? opened.status, cached: true };
  } catch (error) {
    return { doc: null, error: String(error?.message ?? error), cached: true };
  }
}
