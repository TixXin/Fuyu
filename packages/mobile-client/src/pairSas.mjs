import { randomBytes, sha256, timingSafeEqualText } from "./crypto.mjs";
import { fromBase64Url, toBase64Url, utf8 } from "./encoding.mjs";
import { HandshakeError } from "./handshake.mjs";

export const PAIR_PROTOCOL = 2;
export const PAIR_NONCE_BYTES = 32;
export const PAIR_COMMIT_PATTERN = /^[A-Za-z0-9_-]{43}$/;
export const PAIR_REVEAL_TIMEOUT_MS = 5000;
const NONCE_PATTERN = /^[A-Za-z0-9_-]{43}$/;

export function createPairNonce() {
  return toBase64Url(randomBytes(PAIR_NONCE_BYTES));
}

export function isPairNonce(value) {
  return typeof value === "string" && NONCE_PATTERN.test(value) && fromBase64Url(value).length === PAIR_NONCE_BYTES;
}

export async function pairCommit(role, publicKey, nonce) {
  return toBase64Url(await sha256(utf8(`fuyu-pair-commit/2|${role}|${publicKey}|${nonce}`)));
}

export async function checkPairCommit(role, publicKey, nonce, commit) {
  if (!isPairNonce(nonce) || typeof commit !== "string" || !PAIR_COMMIT_PATTERN.test(commit)) return false;
  return timingSafeEqualText(await pairCommit(role, publicKey, nonce), commit);
}

export async function pairSasCode({ desktopPublicKey, phonePublicKey, phoneNonce, desktopNonce }) {
  const digest = await sha256(utf8(`fuyu-pair-sas/2|${desktopPublicKey}|${phonePublicKey}|${phoneNonce}|${desktopNonce}`));
  const value = ((digest[0] << 24) | (digest[1] << 16) | (digest[2] << 8) | digest[3]) >>> 0;
  return String(value % 1_000_000).padStart(6, "0");
}

function pairFailure(code, message) {
  return new HandshakeError(code, message);
}

export async function runPhonePairing(client, { nonce, confirmCode, timeoutMs }) {
  const commit = client.welcome?.pair?.c;
  if (typeof commit !== "string" || !PAIR_COMMIT_PATTERN.test(commit)) throw pairFailure("BAD_WELCOME", "the computer did not start a check-code pairing");
  const offs = [];
  let failure = null;
  const stopped = new Promise((_, reject) => {
    const stop = (error) => {
      failure ??= error;
      reject(failure);
    };
    offs.push(client.on("pair.result", (data) => {
      if (data?.ok === false) stop(pairFailure("DENIED", String(data.reason ?? "rejected").slice(0, 64)));
    }));
    offs.push(client.onClose(() => stop(pairFailure("CLOSED", "link closed"))));
  });
  stopped.catch(() => undefined);
  const race = (work) => Promise.race([work, stopped]);
  try {
    const revealed = await race(client.request("pair.reveal", { n: nonce }, { timeoutMs: PAIR_REVEAL_TIMEOUT_MS }));
    const desktopPublicKey = client.desktop.publicKey;
    if (!(await checkPairCommit("desktop", desktopPublicKey, revealed?.n, commit))) throw pairFailure("PAIR_COMMIT", "the computer's nonce does not match its commitment");
    const code = await pairSasCode({ desktopPublicKey, phonePublicKey: client.identity.publicKey, phoneNonce: nonce, desktopNonce: revealed.n });
    const same = await race(Promise.resolve(confirmCode(code)));
    if (same !== true) {
      failure ??= pairFailure("DENIED", "cancelled");
      await race(client.request("pair.cancel", {}, { timeoutMs: 2000 })).catch(() => undefined);
      throw failure;
    }
    const done = await race(client.request("pair.confirm", {}, { timeoutMs }));
    const { pair: _pair, ...rest } = client.welcome ?? {};
    return { code, welcome: { ...rest, ...(done?.welcome && typeof done.welcome === "object" ? done.welcome : {}) } };
  } catch (error) {
    if (!failure && error?.code === "DISCONNECTED") await stopped.catch(() => undefined);
    throw failure ?? error;
  } finally {
    for (const off of offs) off();
  }
}
