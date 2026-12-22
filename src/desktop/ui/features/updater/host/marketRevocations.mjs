import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { mergeRevoked, openRevoked, revocationOf, revocationsBehind } from "../../../../../../packages/plugin-market/src/index.mjs";
import { readState } from "./marketState.mjs";

export const REVOKED_FILE = "revoked.v3.json";
export const REVOKED_SIG_FILE = "revoked.v3.json.sig";
export const REVOKED_TIMEOUT_MS = 15 * 1000;
export const REVOCATION_WARNINGS = Object.freeze(["network", "bad-signature", "bad-trust", "invalid", "older-serial", "expired", "behind"]);

const rejected = (warning) => Object.assign(new Error(`Revocation list rejected: ${warning}`), { code: warning });

function parseJson(text) {
  try {
    return JSON.parse(text);
  } catch {
    return null;
  }
}

export function readVerifiedCachedRevocations(dataDir, trust, now, lastSerial = undefined) {
  const revokedPath = join(dataDir, REVOKED_FILE);
  const sigPath = join(dataDir, REVOKED_SIG_FILE);
  if (!existsSync(revokedPath) || !existsSync(sigPath)) {
    return { status: "missing", doc: null, error: "missing" };
  }
  try {
    const text = readFileSync(revokedPath, "utf8");
    const signature = parseJson(readFileSync(sigPath, "utf8"));
    if (!signature) return { status: "rejected", doc: null, error: "bad-signature" };
    const minSerial = lastSerial === undefined ? readState(dataDir).revocations?.serial : lastSerial;
    const opened = openRevoked({
      text,
      signature,
      trust,
      lastSerial: Number.isSafeInteger(minSerial) && minSerial >= 0 ? minSerial : undefined,
      now,
    });
    if (opened.status === "ok") return { status: "ok", doc: opened.doc, error: null };
    if (opened.status === "expired") return { status: "expired", doc: opened.doc, error: "expired" };
    return { status: "rejected", doc: null, error: opened.reason ?? opened.status };
  } catch (error) {
    return { status: "rejected", doc: null, error: String(error?.message ?? error) };
  }
}

export function effectiveOfflineRevocations(stateRevocations, cachedRevocations) {
  if (!cachedRevocations?.doc) return stateRevocations;
  const merged = mergeRevoked(stateRevocations, cachedRevocations.doc);
  return merged.ok ? merged.state : stateRevocations;
}

export function checkCachedRevocationFreshness({ doc, cachedRevocations, state }) {
  if (!cachedRevocations || cachedRevocations.status === "missing") {
    return { ok: false, reason: "revocations-missing", problem: "official package cannot be verified without a cached signed revocation list" };
  }
  if (cachedRevocations.status === "expired") {
    return { ok: false, reason: "revocations-stale", problem: "cached revocation list has expired" };
  }
  if (cachedRevocations.status !== "ok" || !cachedRevocations.doc) {
    return { ok: false, reason: "revocations-missing", problem: `cached revocation list failed verification (${cachedRevocations.error ?? "invalid"})` };
  }
  if (revocationsBehind(doc, cachedRevocations.doc) || revocationsBehind(doc, state?.revocations)) {
    return { ok: false, reason: "revocations-stale", problem: "cached revocation list is behind the cached market index" };
  }
  if (state?.revocationWarning) {
    return { ok: false, reason: "revocations-stale", problem: `cached revocation list is not up to date (${state.revocationWarning})` };
  }
  return { ok: true, reason: null, problem: null };
}

export function checkPackageRevocation(revocations, id, version) {
  const rev = id && version ? revocationOf(revocations, id, version) : null;
  if (!rev) return null;
  return {
    level: rev.level,
    blocked: rev.level === "disable",
    reasons: rev.entries.map((entry) => entry.reason),
    entries: rev.entries,
  };
}

export async function refreshRevocations({ downloader, revokedUrl, trust, saved, now, index, mirrors = true }) {
  let newestBehind = null;
  const current = (result) => {
    if (!revocationsBehind(index, result.revocations)) return result;
    if (!newestBehind || result.revocations.serial > newestBehind.revocations.serial) newestBehind = { ...result, warning: result.warning ?? "behind" };
    throw rejected("behind");
  };
  try {
    return await downloader.run(revokedUrl, async (source) => {
      const list = await source.get(revokedUrl, { timeoutMs: REVOKED_TIMEOUT_MS });
      if (list.missing) {
        if ((saved?.serial ?? -1) >= 0) throw rejected("network");
        return current({ revocations: saved, updated: false, warning: null });
      }
      const sig = await source.get(`${revokedUrl}.sig`, { timeoutMs: REVOKED_TIMEOUT_MS });
      const signature = sig.missing ? null : parseJson(sig.text);
      if (!signature) throw rejected("bad-signature");
      const opened = openRevoked({
        text: list.text,
        signature,
        trust,
        lastSerial: (saved?.serial ?? -1) >= 0 ? saved.serial : undefined,
        now,
      });
      if (opened.status !== "ok" && opened.status !== "expired") throw rejected(opened.reason ?? "invalid");
      const merged = mergeRevoked(saved, opened.doc);
      if (!merged.ok) throw rejected(merged.reason ?? "older-serial");
      return current({
        revocations: merged.state,
        updated: true,
        warning: opened.status === "expired" ? "expired" : null,
        text: list.text,
        signature,
      });
    }, "the revocation list", { mirrors });
  } catch (error) {
    if (newestBehind) return newestBehind;
    return { revocations: saved, updated: false, warning: REVOCATION_WARNINGS.includes(error?.code) ? error.code : "invalid" };
  }
}
