import { fingerprint } from "./crypto.mjs";
import { checkPairCommit, createPairNonce, PAIR_COMMIT_PATTERN, PAIR_PROTOCOL, pairCommit, pairSasCode } from "./pairSas.mjs";
import { createRpcError } from "./rpc.mjs";

export const DEFAULT_PAIR_BACKOFF_MS = Object.freeze([15_000, 300_000, 900_000]);
export const MAX_DEVICES = 16;
export const PAIR_WINDOW_MS = 120_000;
export const PAIR_REVEAL_WINDOW_MS = 15_000;
export const PAIR_DRAW_LIMITS = Object.freeze([
  { windowMs: 60_000, max: 5 },
  { windowMs: 3_600_000, max: 20 },
]);
const MAX_PAIR_DENIALS = 256;
const PAIR_DENIAL_RESET_MS = 30 * 60_000;

export class PairRequests {
  constructor(gateway, { onPairRequest = null, onOutdatedPairRequest = null, pairBackoffMs = DEFAULT_PAIR_BACKOFF_MS, pairWindowMs = PAIR_WINDOW_MS, revealWindowMs = PAIR_REVEAL_WINDOW_MS, drawLimits = PAIR_DRAW_LIMITS, setTimer = setTimeout, clearTimer = clearTimeout } = {}) {
    this.gateway = gateway;
    this.onPairRequest = onPairRequest;
    this.onOutdated = onOutdatedPairRequest;
    this.backoffMs = Array.isArray(pairBackoffMs) && pairBackoffMs.length > 0 ? pairBackoffMs : DEFAULT_PAIR_BACKOFF_MS;
    this.windowMs = pairWindowMs;
    this.revealWindowMs = Math.min(revealWindowMs, pairWindowMs);
    this.drawLimits = drawLimits;
    this.draws = [];
    this.setTimer = (run, ms) => setTimer(run, ms);
    this.clearTimer = (timer) => clearTimer(timer);
    this.current = null;
    this.denials = new Map();
  }

  drawsExhausted() {
    const now = this.gateway.now();
    const longest = Math.max(0, ...this.drawLimits.map((limit) => limit.windowMs));
    while (this.draws.length && now - this.draws[0] >= longest) this.draws.shift();
    return this.drawLimits.some((limit) => this.draws.filter((at) => now - at < limit.windowMs).length >= limit.max);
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

  outdated(hello, link) {
    if (this.coolingDown(hello, link)) return { ok: false, reason: "rate-limited" };
    this.recordDenial(hello, link);
    try {
      this.onOutdated?.({ name: hello.name || hello.deviceId.slice(0, 8), link: link.kind });
    } catch {
      return { ok: false, reason: "upgrade-required" };
    }
    return { ok: false, reason: "upgrade-required" };
  }

  async begin(hello, link) {
    const gateway = this.gateway;
    if (!this.onPairRequest || !link || link.shared) return { ok: false, reason: "pair-closed" };
    if (hello.request !== PAIR_PROTOCOL) return this.outdated(hello, link);
    if (!PAIR_COMMIT_PATTERN.test(hello.pairCommit ?? "")) return { ok: false, reason: "rejected" };
    if (!gateway.links.has(link.id)) return { ok: false, reason: "rejected" };
    if (this.coolingDown(hello, link)) return { ok: false, reason: "rate-limited" };
    if (this.drawsExhausted()) return { ok: false, reason: "rate-limited" };
    if (this.current) return { ok: false, reason: "busy" };
    if (gateway.devices.size >= MAX_DEVICES) return { ok: false, reason: "too-many-devices" };
    const controller = new AbortController();
    const pending = { linkId: link.id, link, hello, controller, nonce: createPairNonce(), code: null, approved: false, confirmId: null, session: null, timer: null, settled: false, penalize: false, cancelled: false };
    this.current = pending;
    controller.signal.addEventListener("abort", () => this.end(pending), { once: true });
    this.arm(pending, this.revealWindowMs);
    const commit = await pairCommit("desktop", gateway.identity.publicKey, pending.nonce);
    if (controller.signal.aborted) return { ok: false, reason: "rejected" };
    return { ok: true, pending, welcome: { pair: { v: PAIR_PROTOCOL, c: commit } } };
  }

  arm(pending, ms) {
    this.clearTimer(pending.timer);
    pending.timer = this.setTimer(() => {
      pending.penalize = true;
      void this.deny(pending, "timeout");
    }, ms);
    pending.timer?.unref?.();
  }

  release(pending) {
    this.clearTimer(pending.timer);
    if (this.current === pending) this.current = null;
  }

  end(pending) {
    this.release(pending);
    if (pending.settled || (pending.cancelled && !pending.penalize) || (!pending.code && !pending.penalize)) return;
    pending.settled = true;
    this.recordDenial(pending.hello, pending.link);
  }

  live(pending) {
    return this.current === pending && !pending.controller.signal.aborted;
  }

  async sendRaw(session, message) {
    try {
      session.link.send(await session.channel.seal(message));
    } catch {
      return;
    }
  }

  async handle(session, request) {
    const pending = session.pairing;
    const answer = (r) => this.sendRaw(session, { t: "res", id: request.id, ok: true, r });
    const fail = (code, message) => this.sendRaw(session, { t: "res", id: request.id, ok: false, e: createRpcError(code, message) });
    if (!pending || !this.live(pending)) return fail("NOT_PAIRED", "this phone is not paired");
    if (request.m === "pair.reveal") return this.reveal(pending, request, answer, fail);
    if (request.m === "pair.confirm") {
      if (!pending.code || pending.confirmId !== null) return fail("BAD_STATE", "reveal the nonce first");
      pending.confirmId = request.id;
      return this.settle(pending);
    }
    if (request.m === "pair.cancel") {
      if (!pending.penalize) pending.cancelled = true;
      await answer({});
      pending.controller.abort();
      pending.link.close(4403, "cancelled");
      return undefined;
    }
    return fail("NOT_PAIRED", "this phone is not paired");
  }

  async reveal(pending, request, answer, fail) {
    if (pending.code) return fail("BAD_STATE", "the nonce was already revealed");
    const { hello } = pending;
    const nonce = request.p?.n;
    if (!(await checkPairCommit("phone", hello.publicKey, nonce, hello.pairCommit))) {
      pending.penalize = true;
      this.end(pending);
      await fail("PAIR_COMMIT", "the revealed nonce does not match the commitment");
      pending.controller.abort();
      pending.link.close(4403, "commit");
      return undefined;
    }
    if (!this.live(pending)) return undefined;
    const identity = this.gateway.identity;
    const code = await pairSasCode({ desktopPublicKey: identity.publicKey, phonePublicKey: hello.publicKey, phoneNonce: nonce, desktopNonce: pending.nonce });
    if (!this.live(pending)) return undefined;
    pending.code = code;
    this.draws.push(this.gateway.now());
    this.arm(pending, this.windowMs);
    await answer({ n: pending.nonce });
    void this.prompt(pending);
    return undefined;
  }

  async prompt(pending) {
    const { hello, link, controller } = pending;
    const withdrawn = new Promise((resolve) => controller.signal.addEventListener("abort", () => resolve(false), { once: true }));
    let approved = false;
    try {
      const request = { deviceId: hello.deviceId, name: hello.name || hello.deviceId.slice(0, 8), publicKey: hello.publicKey, fingerprint: await fingerprint(hello.publicKey), code: pending.code, link: link.kind, signal: controller.signal };
      if (!this.live(pending)) return;
      approved = (await Promise.race([Promise.resolve(this.onPairRequest(request)), withdrawn])) === true;
    } catch {
      approved = false;
    }
    if (!this.live(pending)) return;
    if (!approved) {
      await this.deny(pending, "rejected");
      return;
    }
    pending.approved = true;
    await this.settle(pending);
  }

  async deny(pending, reason) {
    if (!this.live(pending)) return;
    this.release(pending);
    if (pending.session) await this.sendRaw(pending.session, { t: "evt", n: "pair.result", d: { ok: false, reason } });
    pending.controller.abort();
    pending.link.close(4403, reason);
  }

  async settle(pending) {
    if (!pending.approved || pending.confirmId === null || !this.live(pending)) return;
    const gateway = this.gateway;
    const { hello, link, session } = pending;
    if (gateway.seenNonces.has(hello.nonce)) {
      gateway.stats.replayed++;
      await this.deny(pending, "replayed");
      return;
    }
    if (gateway.devices.has(hello.deviceId) || gateway.devices.size >= MAX_DEVICES) {
      await this.deny(pending, "too-many-devices");
      return;
    }
    pending.settled = true;
    this.release(pending);
    gateway.recordNonce(hello.nonce);
    this.clearDenial(hello, link);
    session.pairing = null;
    const device = gateway.addDevice(hello);
    const key = `${link.id}:${hello.deviceId}`;
    if (!gateway.links.has(link.id) || gateway.sessions.get(key) !== session) {
      gateway.revoke(device.id);
      return;
    }
    session.verified = true;
    await gateway.sendTo(session, { t: "res", id: pending.confirmId, ok: true, r: { welcome: { desktop: gateway.desktop, ...gateway.welcome() } } });
    gateway.onSessionsChanged(gateway.listDevices());
  }
}
