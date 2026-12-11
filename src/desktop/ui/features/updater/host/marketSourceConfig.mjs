import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { keyIdOf } from "../../../../../../packages/plugin-market/src/index.mjs";
import { isObject, marketError } from "./marketStore.mjs";

export const SOURCES_FILE = "market-sources.json";
export const MAX_SOURCES = 8;

const NAME_MAX = 40;
const URL_MAX = 2048;
const BASE64 = /^[A-Za-z0-9+/]+={0,2}$/;
const SOURCE_ID = /^team-[0-9a-f]{16}$/;
const CONTROL = /[\u0000-\u001f\u007f]/;
const CLAIMS_OFFICIAL = /official|官方/i;

export const isSourceId = (value) => typeof value === "string" && SOURCE_ID.test(value);

export const sourceIdOf = (keyId) => `team-${keyId}`;

export function parsePublicKey(text) {
  if (typeof text !== "string") return null;
  const value = text.trim();
  if (!BASE64.test(value)) return null;
  const raw = Buffer.from(value, "base64");
  return raw.length === 32 ? { keyId: keyIdOf(raw), publicKey: raw.toString("base64") } : null;
}

export function secureUrl(value, label) {
  let parsed;
  try {
    parsed = new URL(typeof value === "string" ? value.trim() : "");
  } catch {
    throw marketError("bad-params", `${label} is not a valid address`);
  }
  if (parsed.protocol !== "https:") throw marketError("source-insecure", `${label} must use https`);
  if (!parsed.hostname || parsed.username || parsed.password) throw marketError("bad-params", `${label} must not carry credentials`);
  if (parsed.search || parsed.hash || parsed.pathname === "/") throw marketError("bad-params", `${label} must be the address of a file, without a query or fragment`);
  if (parsed.href.length > URL_MAX) throw marketError("bad-params", `${label} is too long`);
  return parsed.href;
}

export function trustedKeyIds(trust) {
  const ids = new Set();
  for (const list of [trust?.index, trust?.revocation, trust?.package]) {
    for (const key of Array.isArray(list) ? list : []) if (typeof key?.keyId === "string") ids.add(key.keyId);
  }
  return ids;
}

function sourceKeyIds(sources) {
  return new Set(sources.flatMap((source) => [...source.trust.index, ...source.trust.revocation].map((key) => key.keyId)));
}

function cleanName(value) {
  const name = typeof value === "string" ? value.trim() : "";
  if (!name || name.length > NAME_MAX || CONTROL.test(name)) throw marketError("bad-params", `name must be 1 to ${NAME_MAX} characters without control characters`);
  if (CLAIMS_OFFICIAL.test(name)) throw marketError("bad-params", "a team source cannot call itself official");
  return name;
}

export function buildSource(params, { officialTrust, existing = [] }) {
  if (!isObject(params)) throw marketError("bad-params", "a source needs { name, indexUrl, indexPublicKey }");
  const name = cleanName(params.name);
  const indexUrl = secureUrl(params.indexUrl, "indexUrl");
  const indexKey = parsePublicKey(params.indexPublicKey);
  if (!indexKey) throw marketError("bad-params", "indexPublicKey must be a base64 Ed25519 public key (32 bytes)");
  const hasRevoked = params.revokedUrl !== undefined && params.revokedUrl !== null && params.revokedUrl !== "";
  const hasRevocationKey = params.revocationPublicKey !== undefined && params.revocationPublicKey !== null && params.revocationPublicKey !== "";
  if (hasRevoked !== hasRevocationKey) throw marketError("bad-params", "revokedUrl and revocationPublicKey go together");
  const revokedUrl = hasRevoked ? secureUrl(params.revokedUrl, "revokedUrl") : null;
  const revocationKey = hasRevocationKey ? parsePublicKey(params.revocationPublicKey) : null;
  if (hasRevocationKey && !revocationKey) throw marketError("bad-params", "revocationPublicKey must be a base64 Ed25519 public key (32 bytes)");
  const id = sourceIdOf(indexKey.keyId);
  if (existing.some((source) => source.id === id)) throw marketError("source-duplicate", "a source with this key is already added");
  if (existing.length >= MAX_SOURCES) throw marketError("bad-params", `at most ${MAX_SOURCES} team sources can be added`);
  if (revocationKey && revocationKey.keyId === indexKey.keyId) throw marketError("bad-trust", "the index key and the revocation key must differ");
  const taken = new Set([...trustedKeyIds(officialTrust), ...sourceKeyIds(existing)]);
  for (const key of [indexKey, revocationKey]) {
    if (key && taken.has(key.keyId)) throw marketError("source-untrusted", "this key already belongs to the official market or to another source");
  }
  return { id, name, indexUrl, revokedUrl, trust: { index: [indexKey], revocation: revocationKey ? [revocationKey] : [] }, addedAt: 0 };
}

function fromFile(raw) {
  if (!isObject(raw)) return null;
  try {
    const indexKey = parsePublicKey(raw.indexPublicKey);
    if (!indexKey || raw.id !== sourceIdOf(indexKey.keyId)) return null;
    const revocationKey = raw.revocationPublicKey ? parsePublicKey(raw.revocationPublicKey) : null;
    if (raw.revocationPublicKey && !revocationKey) return null;
    const revokedUrl = raw.revokedUrl ? secureUrl(raw.revokedUrl, "revokedUrl") : null;
    if (Boolean(revokedUrl) !== Boolean(revocationKey) || revocationKey?.keyId === indexKey.keyId) return null;
    return {
      id: raw.id,
      name: cleanName(raw.name),
      indexUrl: secureUrl(raw.indexUrl, "indexUrl"),
      revokedUrl,
      trust: { index: [indexKey], revocation: revocationKey ? [revocationKey] : [] },
      addedAt: Number.isSafeInteger(raw.addedAt) ? raw.addedAt : 0,
    };
  } catch {
    return null;
  }
}

export function readSources(file) {
  if (!file || !existsSync(file)) return [];
  try {
    const raw = JSON.parse(readFileSync(file, "utf8"));
    const seen = new Set();
    const sources = [];
    for (const item of Array.isArray(raw?.sources) ? raw.sources : []) {
      const source = fromFile(item);
      if (!source || seen.has(source.id)) continue;
      seen.add(source.id);
      sources.push(source);
      if (sources.length >= MAX_SOURCES) break;
    }
    return sources;
  } catch {
    return [];
  }
}

export function writeSources(file, sources) {
  const body = {
    version: 1,
    sources: sources.map((source) => ({
      id: source.id,
      name: source.name,
      indexUrl: source.indexUrl,
      indexPublicKey: source.trust.index[0].publicKey,
      ...(source.revokedUrl ? { revokedUrl: source.revokedUrl, revocationPublicKey: source.trust.revocation[0].publicKey } : {}),
      addedAt: source.addedAt,
    })),
  };
  mkdirSync(dirname(file), { recursive: true });
  const temp = `${file}.${process.pid}.tmp`;
  writeFileSync(temp, `${JSON.stringify(body, null, 2)}\n`, "utf8");
  renameSync(temp, file);
}

export const fingerprintOf = (keyId) => keyId.replace(/(.{4})(?=.)/g, "$1 ");
