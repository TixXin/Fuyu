import { ecdh, hkdf, randomBytes, sha256 } from "./crypto.mjs";
import { toBase64Url, utf8 } from "./encoding.mjs";

export const PUSH_GATEWAY_TIMEOUT_MS = 8000;
const RETRY_STATUSES = new Set([0, 429, 500, 502, 503, 504]);

export async function deriveWakeKey(privateKey, peerPublicKey, salt) {
  return hkdf(await ecdh(privateKey, peerPublicKey), salt, "fuyu-mobile/v1 push-wake", 32);
}

export async function pushRoomTag(room) {
  return toBase64Url((await sha256(utf8(`fuyu-push-room/1|${room}`))).subarray(0, 16));
}

export function wakeMessage(fields) {
  const { v, d, n, c } = fields.envelope;
  const base = ["fuyu-push-wake/1", fields.grant, String(fields.ts), fields.nonce, fields.kind, String(v), d, n, c, fields.collapseId ?? "", String(fields.ttlSeconds)];
  if (!fields.live) return base.join("\n");
  const live = fields.live;
  return [
    ...base,
    live.event,
    String(live.timestamp),
    live.priority === undefined ? "" : String(live.priority),
    live.staleDate === undefined ? "" : String(live.staleDate),
    live.dismissalDate === undefined ? "" : String(live.dismissalDate),
    live.relevanceScore === undefined ? "" : String(live.relevanceScore),
    live.alert ? "1" : "",
  ].join("\n");
}

export function revokeMessage(fields) {
  return ["fuyu-push-revoke/1", fields.grant, String(fields.ts), fields.nonce].join("\n");
}

async function hmac(key, message) {
  const subtle = globalThis.crypto.subtle;
  const imported = await subtle.importKey("raw", key, { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  return toBase64Url(new Uint8Array(await subtle.sign("HMAC", imported, utf8(message))));
}

export function pushGatewayBase(url) {
  if (typeof url !== "string" || url.length > 512) return null;
  try {
    const parsed = new URL(url.trim());
    const local = ["localhost", "127.0.0.1", "[::1]"].includes(parsed.hostname);
    if (parsed.protocol !== "https:" && !(parsed.protocol === "http:" && local)) return null;
    if (parsed.search || parsed.hash || parsed.username || parsed.password) return null;
    return `${parsed.origin}${parsed.pathname.replace(/\/+$/, "")}`;
  } catch {
    return null;
  }
}

export function createPushGatewayClient({ url, accessCode = null, fetchImpl = globalThis.fetch, now = () => Date.now(), timeoutMs = PUSH_GATEWAY_TIMEOUT_MS }) {
  const base = pushGatewayBase(url);
  if (!base) throw Object.assign(new Error("push gateway must be an https address"), { code: "BAD_GATEWAY_URL" });

  async function post(path, body) {
    const headers = { "content-type": "application/json" };
    if (accessCode) headers["x-fuyu-access-code"] = accessCode;
    let response;
    try {
      response = await fetchImpl(`${base}${path}`, { method: "POST", headers, body: JSON.stringify(body), signal: AbortSignal.timeout(timeoutMs) });
    } catch {
      return { ok: false, status: 0, code: "UNREACHABLE", retryable: true };
    }
    let answer = {};
    try {
      answer = await response.json();
    } catch {
      answer = {};
    }
    const code = typeof answer?.code === "string" ? answer.code : "";
    const retryAfter = Number.isFinite(answer?.retryAfter) ? answer.retryAfter : null;
    if (response.ok) return { ok: true, status: response.status, body: answer };
    return { ok: false, status: response.status, code, retryAfter, retryable: RETRY_STATUSES.has(response.status) && code !== "PLATFORM_DISABLED" };
  }

  return {
    base,
    async grant({ platform, token, environment, language, wakeKey, room, purpose }) {
      const payload = { platform, token, environment, language, wakeKey: toBase64Url(wakeKey), room };
      if (purpose && purpose !== "push") payload.purpose = purpose;
      const result = await post("/v1/push/grant", payload);
      if (result.ok && (typeof result.body.grant !== "string" || !Number.isFinite(result.body.expiresAt))) return { ok: false, status: result.status, code: "BAD_ANSWER", retryable: false };
      return result.ok ? { ok: true, grant: result.body.grant, expiresAt: result.body.expiresAt } : result;
    },
    async wake({ grant, wakeKey, kind, envelope, collapseId, ttlSeconds, live }) {
      const fields = { grant, ts: now(), nonce: toBase64Url(randomBytes(16)), kind, envelope, ttlSeconds };
      if (collapseId) fields.collapseId = collapseId;
      if (live) fields.live = live;
      return post("/v1/wake", { ...fields, mac: await hmac(wakeKey, wakeMessage(fields)) });
    },
    async revoke({ grant, wakeKey }) {
      const fields = { grant, ts: now(), nonce: toBase64Url(randomBytes(16)) };
      return post("/v1/push/revoke", { ...fields, mac: await hmac(wakeKey, revokeMessage(fields)) });
    },
  };
}
