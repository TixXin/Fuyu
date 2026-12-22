import { fetchVerifiedIndex } from "./marketIndex.mjs";
import { refreshRevocations } from "./marketRevocations.mjs";
import { PRIVATE_MARKET, dropSourceIndex, readSourceState, saveSourceIndex, writeSourceState } from "./marketSourceStore.mjs";
import { toTimestamp } from "./marketStore.mjs";
import { warningSince } from "./marketUpdatePause.mjs";

export const REJECTING_CODES = Object.freeze(["bad-signature", "bad-trust", "invalid"]);

export async function refreshPrivateSource({ source, dataDir, downloader, now }) {
  const state = readSourceState(dataDir, source.id);
  try {
    const fetched = await fetchVerifiedIndex({
      downloader,
      indexUrl: source.indexUrl,
      trust: source.trust,
      lastSerial: state.lastSerial ?? undefined,
      now,
      market: PRIVATE_MARKET,
      mirrors: false,
    });
    let revocations = state.revocations;
    let revocationWarning = null;
    let revocationsUpdated = false;
    if (source.revokedUrl) {
      const revoked = await refreshRevocations({ downloader, revokedUrl: source.revokedUrl, trust: source.trust, saved: state.revocations, now, index: fetched.doc, mirrors: false });
      revocations = revoked.revocations;
      revocationWarning = revoked.warning;
      revocationsUpdated = revoked.updated;
    }
    saveSourceIndex(dataDir, source.id, fetched.text, fetched.signature);
    writeSourceState(dataDir, source.id, { lastSerial: fetched.doc.serial, revocations, updatedAt: toTimestamp(now), lastError: null, revocationWarning, revocationWarningSince: warningSince(state, revocationWarning, toTimestamp(now)) });
    return { ok: true, doc: fetched.doc, revocationsUpdated };
  } catch (error) {
    const code = typeof error?.code === "string" ? error.code : "network";
    if (REJECTING_CODES.includes(code)) dropSourceIndex(dataDir, source.id);
    writeSourceState(dataDir, source.id, { ...state, lastError: code });
    return { ok: false, code, error };
  }
}
