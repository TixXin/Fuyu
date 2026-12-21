import { pairCheckCode } from "./crypto.mjs";

export const DEFAULT_PAIR_BACKOFF_MS = Object.freeze([15_000, 300_000, 900_000]);
export const MAX_DEVICES = 16;
const MAX_PAIR_DENIALS = 256;
const PAIR_DENIAL_RESET_MS = 30 * 60_000;

export class PairRequests {
  constructor(gateway, { onPairRequest = null, pairBackoffMs = DEFAULT_PAIR_BACKOFF_MS } = {}) {
    this.gateway = gateway;
    this.onPairRequest = onPairRequest;
    this.backoffMs = Array.isArray(pairBackoffMs) && pairBackoffMs.length > 0 ? pairBackoffMs : DEFAULT_PAIR_BACKOFF_MS;
    this.current = null;
    this.denials = new Map();
    this.asked = new Set();
  }

  prune(now) {
    for (const [key, entry] of this.denials) {
      if (now - entry.lastAt >= PAIR_DENIAL_RESET_MS && entry.until <= now) this.denials.delete(key);
    }
  }

  sourceKeys(hello, link) {
    const keys = [];
    if (link?.source) keys.push(`ip:${link.source}`);
    if (hello?.deviceId) keys.push(`dev:${hello.deviceId}`);
    return keys;
  }

  coolingDown(hello, link) {
    this.gateway.pruneTokens();
    const now = this.gateway.now();
    for (const key of this.sourceKeys(hello, link)) {
      const entry = this.denials.get(key);
      if (entry && entry.until > now) return true;
    }
    return false;
  }

  recordDenial(hello, link) {
    this.gateway.pruneTokens();
    const now = this.gateway.now();
    for (const key of this.sourceKeys(hello, link)) {
      const prev = this.denials.get(key);
      const count = (prev?.count ?? 0) + 1;
      const delay = this.backoffMs[Math.min(count - 1, this.backoffMs.length - 1)] ?? 0;
      if (prev) this.denials.delete(key);
      while (this.denials.size >= MAX_PAIR_DENIALS) {
        this.denials.delete(this.denials.keys().next().value);
      }
      this.denials.set(key, { count, until: now + delay, lastAt: now });
    }
  }

  clearDenial(hello, link) {
    for (const key of this.sourceKeys(hello, link)) {
      this.denials.delete(key);
    }
  }

  isAwaiting(link) {
    return Boolean(link && this.current?.linkId === link.id);
  }

  abortFor(link) {
    if (this.current?.linkId === link.id) this.current.controller.abort();
  }

  async ask(hello, link) {
    const gateway = this.gateway;
    if (!this.onPairRequest || !link || link.shared) return { ok: false, reason: "not-paired" };
    if (!gateway.links.has(link.id)) return { ok: false, reason: "rejected" };
    if (this.coolingDown(hello, link)) return { ok: false, reason: "rejected" };
    if (this.current) return { ok: false, reason: "busy" };
    if (gateway.devices.size >= MAX_DEVICES) return { ok: false, reason: "too-many-devices" };
    const controller = new AbortController();
    this.current = { linkId: link.id, controller };
    let approved = false;
    const withdrawn = new Promise((resolve) => controller.signal.addEventListener("abort", () => resolve(false), { once: true }));
    try {
      const code = await pairCheckCode(gateway.identity.publicKey, hello.publicKey);
      if (controller.signal.aborted) return { ok: false, reason: "rejected" };
      const asked = Promise.resolve(this.onPairRequest({ deviceId: hello.deviceId, name: hello.name || hello.deviceId.slice(0, 8), publicKey: hello.publicKey, code, link: link.kind, signal: controller.signal }));
      approved = (await Promise.race([asked, withdrawn])) === true;
    } catch {
      approved = false;
    } finally {
      if (this.current?.controller === controller) this.current = null;
    }
    if (controller.signal.aborted) return { ok: false, reason: "rejected" };
    if (!approved) {
      this.recordDenial(hello, link);
      return { ok: false, reason: "rejected" };
    }
    if (gateway.seenNonces.has(hello.nonce)) {
      gateway.stats.replayed++;
      return { ok: false, reason: "replayed" };
    }
    if (gateway.devices.has(hello.deviceId) || gateway.devices.size >= MAX_DEVICES) return { ok: false, reason: "too-many-devices" };
    gateway.recordNonce(hello.nonce);
    this.clearDenial(hello, link);
    this.asked.add(hello.deviceId);
    return { ok: true, device: gateway.addDevice(hello) };
  }
}
