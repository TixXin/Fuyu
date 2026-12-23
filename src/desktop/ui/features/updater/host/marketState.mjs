import { join } from "node:path";
import { DATA_DIR } from "../../../../../../packages/plugin-base/src/host/data.mjs";
import { readDataFile, writeDataFile } from "../../../../../../packages/plugin-base/src/host/data-file.mjs";
import { emptyRevocations } from "../../../../../../packages/plugin-market/src/index.mjs";
import { normalizeAutoUpdated } from "./marketAutoUpdated.mjs";
import { normalizeBeta } from "./marketBeta.mjs";

export const STATE_FILE = "market-state.json";

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);
const STATE_REV = Symbol("marketStateRev");

export function normalizeTrustedAuthors(raw) {
  if (!isObject(raw)) return {};
  const out = {};
  for (const [name, pin] of Object.entries(raw)) {
    if (!isObject(pin) || typeof pin.repository !== "string" || !pin.repository) continue;
    out[name] = {
      keyId: typeof pin.keyId === "string" && pin.keyId ? pin.keyId : null,
      ...(typeof pin.publicKey === "string" && pin.publicKey ? { publicKey: pin.publicKey } : {}),
      repository: pin.repository,
    };
  }
  return out;
}

export function normalizeManualSignatures(raw) {
  if (!isObject(raw)) return {};
  const out = {};
  for (const [id, entry] of Object.entries(raw)) {
    if (!isObject(entry) || typeof entry.version !== "string" || !entry.version) continue;
    const status = entry.status === "verified-market" || entry.status === "verified-author" || entry.status === "unverified" ? entry.status : null;
    if (!status) continue;
    const role = entry.role === "market" || entry.role === "author" ? entry.role : null;
    const keyId = typeof entry.keyId === "string" && entry.keyId ? entry.keyId : null;
    const reason = entry.reason === "missing" || entry.reason === "mismatch" ? entry.reason : null;
    const sha256 = typeof entry.sha256 === "string" && /^[0-9a-f]{64}$/.test(entry.sha256) ? entry.sha256 : null;
    out[id] = { version: entry.version, status, role, keyId, reason, ...(sha256 ? { sha256 } : {}) };
  }
  return out;
}

export function normalizePins(raw) {
  if (!isObject(raw)) return {};
  const out = {};
  for (const [name, pin] of Object.entries(raw)) {
    if (isObject(pin) && typeof pin.id === "string" && pin.id && typeof pin.name === "string") out[name] = { id: pin.id, name: pin.name };
  }
  return out;
}

export function normalizeLastSource(raw) {
  return isObject(raw) && typeof raw.name === "string" && raw.name && typeof raw.at === "number" ? { name: raw.name, at: raw.at } : null;
}

export function normalizeRevokedDisabled(raw) {
  if (!isObject(raw)) return {};
  const out = {};
  for (const [id, entry] of Object.entries(raw)) {
    if (!isObject(entry) || typeof entry.wasEnabled !== "boolean" || typeof entry.version !== "string" || !entry.version) continue;
    out[id] = { wasEnabled: entry.wasEnabled, version: entry.version, at: typeof entry.at === "number" ? entry.at : 0 };
  }
  return out;
}

function parseState(raw) {
  if (!isObject(raw)) throw new Error("it is not a market state");
  return raw;
}

export function readState(dataDir) {
  const statePath = join(dataDir, STATE_FILE);
  const empty = () => ({ manualAllowed: false, lastIndexSerial: null, revocations: emptyRevocations(), trustedAuthors: {}, manualSignatures: {}, revokedDisabled: {}, updatedAt: null, lastError: null, revocationWarning: null, revocationWarningSince: null, lastSource: null, autoUpdated: null, beta: {}, pluginSources: {} });
  const found = readDataFile(statePath, parseState);
  const raw = found.value;
  const out = !raw
    ? empty()
    : {
        manualAllowed: raw?.manualAllowed === true,
        lastIndexSerial: Number.isSafeInteger(raw?.lastIndexSerial) ? raw.lastIndexSerial : null,
        revocations: isObject(raw?.revocations) && Array.isArray(raw.revocations.entries) ? raw.revocations : emptyRevocations(),
        trustedAuthors: normalizeTrustedAuthors(raw?.trustedAuthors),
        manualSignatures: normalizeManualSignatures(raw?.manualSignatures),
        revokedDisabled: normalizeRevokedDisabled(raw?.revokedDisabled),
        updatedAt: typeof raw?.updatedAt === "number" ? raw.updatedAt : null,
        lastError: typeof raw?.lastError === "string" ? raw.lastError : null,
        revocationWarning: typeof raw?.revocationWarning === "string" ? raw.revocationWarning : null,
        revocationWarningSince: typeof raw?.revocationWarningSince === "number" ? raw.revocationWarningSince : null,
        lastSource: normalizeLastSource(raw?.lastSource),
        autoUpdated: normalizeAutoUpdated(raw?.autoUpdated),
        beta: normalizeBeta(raw?.beta),
        pluginSources: normalizePins(raw?.pluginSources),
      };
  out[STATE_REV] = found.rev;
  return out;
}

export function writeState(dataDir, state) {
  const options = isObject(state) && Object.hasOwn(state, STATE_REV) ? { rev: state[STATE_REV] } : {};
  writeDataFile(join(dataDir, STATE_FILE), `${JSON.stringify(state, null, 2)}\n`, parseState, options);
}

export function applyMapDiff(current, before, after) {
  const out = { ...current };
  for (const key of Object.keys(before)) if (!Object.hasOwn(after, key)) delete out[key];
  for (const [key, value] of Object.entries(after)) if (before[key] !== value) out[key] = value;
  return out;
}

export function updateState(dataDir, base, build) {
  if (!isObject(base) || !Object.hasOwn(base, STATE_REV) || base[STATE_REV] === null) {
    writeState(dataDir, isObject(base) ? base : { [STATE_REV]: null });
    return;
  }
  const latest = readState(dataDir);
  if (latest[STATE_REV] === null) {
    writeState(dataDir, latest);
    return;
  }
  writeState(dataDir, { ...latest, ...build(latest), [STATE_REV]: latest[STATE_REV] });
}

export function installRecordsOf(pluginsDir) {
  let state = null;
  return (id, entry) => {
    if (entry?.source) return { source: entry.source === "manual" ? "manual" : "market", unreviewed: entry.unreviewed === true };
    state ??= readState(join(pluginsDir, DATA_DIR, "updater"));
    const market = Object.hasOwn(state.trustedAuthors, id) && !Object.hasOwn(state.manualSignatures, id);
    return { source: market ? "market" : "manual", unreviewed: market && Object.hasOwn(state.pluginSources, id) };
  };
}
