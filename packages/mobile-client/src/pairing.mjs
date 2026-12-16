import { decodeJson, encodeJson } from "./encoding.mjs";
import { decodeWakeTargets, encodeWakeTargets } from "./wake.mjs";

export const PAIRING_PREFIX = "fuyu-pair:1:";
export const PAIRING_TTL_MS = 5 * 60 * 1000;
export const LINK_KINDS = Object.freeze(["lan", "tailscale", "relay"]);

const ID_PATTERN = /^[A-Za-z0-9_-]{8,128}$/;
const MAX_ENDPOINTS = 8;

export class PairingError extends Error {
  constructor(code, message) {
    super(message);
    this.name = "PairingError";
    this.code = code;
  }
}

function isWsUrl(value) {
  if (typeof value !== "string" || value.length > 512) return false;
  try {
    const url = new URL(value);
    return (url.protocol === "ws:" || url.protocol === "wss:") && !url.search && !url.username && !url.password;
  } catch {
    return false;
  }
}

function urls(list) {
  if (list === undefined) return [];
  if (!Array.isArray(list)) throw new PairingError("BAD_PAYLOAD", "endpoint list must be an array");
  return list.filter(isWsUrl).slice(0, MAX_ENDPOINTS);
}

function readRelay(relay) {
  if (relay === undefined || relay === null) return null;
  if (typeof relay !== "object" || !isWsUrl(relay.u) || !ID_PATTERN.test(relay.r ?? "")) throw new PairingError("BAD_PAYLOAD", "relay entry is invalid");
  const out = { url: relay.u, room: relay.r };
  if (typeof relay.a === "string" && relay.a.length > 0 && relay.a.length <= 256) out.accessCode = relay.a;
  return out;
}

export function encodePairing({ desktop, endpoints, token, expiresAt, wake }) {
  const body = { v: 1, id: desktop.id, pk: desktop.publicKey, nm: desktop.name ?? "", lan: endpoints.lan ?? [], ts: endpoints.tailscale ?? [], tk: token, exp: expiresAt };
  if (endpoints.relay) {
    body.rl = { u: endpoints.relay.url, r: endpoints.relay.room };
    if (endpoints.relay.accessCode) body.rl.a = endpoints.relay.accessCode;
  }
  const encodedWake = encodeWakeTargets(wake);
  if (encodedWake.length > 0) body.wk = encodedWake;
  return PAIRING_PREFIX + encodeJson(body);
}

export function readEndpoints(body) {
  return { lan: urls(body.lan), tailscale: urls(body.ts), relay: readRelay(body.rl) };
}

export function decodePairing(text, now = Date.now()) {
  if (typeof text !== "string" || !text.startsWith(PAIRING_PREFIX)) throw new PairingError("NOT_PAIRING", "not a Fuyu pairing code");
  let body;
  try {
    body = decodeJson(text.slice(PAIRING_PREFIX.length).trim());
  } catch {
    throw new PairingError("BAD_PAYLOAD", "pairing code is damaged");
  }
  if (!body || body.v !== 1 || !ID_PATTERN.test(body.id ?? "") || typeof body.pk !== "string" || typeof body.tk !== "string" || !Number.isFinite(body.exp)) {
    throw new PairingError("BAD_PAYLOAD", "pairing code is incomplete");
  }
  if (body.exp <= now) throw new PairingError("EXPIRED", "pairing code has expired");
  const endpoints = readEndpoints(body);
  if (!endpoints.lan.length && !endpoints.tailscale.length && !endpoints.relay) throw new PairingError("NO_ENDPOINT", "pairing code has no address to connect to");
  const wake = decodeWakeTargets(body.wk);
  return {
    desktop: { id: body.id, publicKey: body.pk, name: typeof body.nm === "string" ? body.nm.slice(0, 64) : "" },
    endpoints,
    token: body.tk,
    expiresAt: body.exp,
    ...(wake.length > 0 ? { wake } : {}),
  };
}

export function candidatesFor(endpoints) {
  const out = [];
  for (const url of endpoints.lan ?? []) out.push({ kind: "lan", url });
  for (const url of endpoints.tailscale ?? []) out.push({ kind: "tailscale", url });
  if (endpoints.relay) out.push({ kind: "relay", url: endpoints.relay.url, room: endpoints.relay.room, accessCode: endpoints.relay.accessCode });
  return out;
}

function rank(candidate, last) {
  if (!last?.kind || candidate.kind !== last.kind) return 2;
  return last.url && candidate.url === last.url ? 0 : 1;
}

export function orderCandidates(candidates, { network = "unknown", last = null } = {}) {
  const offLan = candidates.filter((candidate) => candidate.kind !== "lan");
  const usable = network === "cellular" && offLan.length ? offLan : [...candidates];
  const known = (value) => value && value !== "unknown";
  if (known(last?.network) && known(network) && last.network !== network) return usable;
  return usable.map((candidate, index) => ({ candidate, index, rank: rank(candidate, last) })).sort((a, b) => a.rank - b.rank || a.index - b.index).map((entry) => entry.candidate);
}
