import { acceptHello, handshakeKind, HandshakeError, MAX_CLOCK_SKEW_MS } from "./handshake.mjs";
import { pairCheckCode, randomBytes, timingSafeEqualText } from "./crypto.mjs";
import { toBase64Url } from "./encoding.mjs";
import { PAIRING_TTL_MS } from "./pairing.mjs";
import { createRpcError, isRequest } from "./rpc.mjs";

const MAX_DEVICES = 16;
const MAX_PENDING_TOKENS = 4;
export const MAX_SEEN_NONCES = 4096;
export const DEFAULT_PAIR_BACKOFF_MS = Object.freeze([15_000, 300_000, 900_000]);
const MAX_PAIR_DENIALS = 256;
const PAIR_DENIAL_RESET_MS = 30 * 60_000;

export class DesktopGateway {
  constructor({ identity, desktop, devices = [], handlers = {}, welcome = () => ({}), now = () => Date.now(), onDevicesChanged = () => {}, onSessionsChanged = () => {}, onPairRequest = null, maxSeenNonces = MAX_SEEN_NONCES, pairBackoffMs = DEFAULT_PAIR_BACKOFF_MS }) {
    this.identity = identity;
    this.desktop = desktop;
    this.devices = new Map(devices.map((device) => [device.id, { ...device }]));
    this.handlers = handlers;
    this.welcome = welcome;
    this.now = now;
    this.onDevicesChanged = onDevicesChanged;
    this.onSessionsChanged = onSessionsChanged;
    this.hellos = new Map();
    this.onPairRequest = onPairRequest;
    this.maxSeenNonces = Math.max(1, maxSeenNonces);
    this.pairBackoffMs = Array.isArray(pairBackoffMs) && pairBackoffMs.length > 0 ? pairBackoffMs : DEFAULT_PAIR_BACKOFF_MS;
    this.pairRequest = null;
    this.pairDenials = new Map();
    this.askedDevices = new Set();
    this.tokens = new Map();
    this.seenNonces = new Map();
    this.sessions = new Map();
    this.sessionSeq = 0;
    this.links = new Map();
    this.stats = { replayed: 0, rejected: 0 };
  }

  createPairingToken(ttlMs = PAIRING_TTL_MS) {
    this.pruneTokens();
    while (this.tokens.size >= MAX_PENDING_TOKENS) this.tokens.delete(this.tokens.keys().next().value);
    const token = toBase64Url(randomBytes(24));
    const expiresAt = this.now() + ttlMs;
    this.tokens.set(token, expiresAt);
    return { token, expiresAt };
  }

  cancelPairing() { this.tokens.clear(); }

  trackHello(linkId) {
    this.hellos.set(linkId, (this.hellos.get(linkId) ?? 0) + 1);
    return () => void ((this.hellos.get(linkId) ?? 1) > 1 ? this.hellos.set(linkId, this.hellos.get(linkId) - 1) : this.hellos.delete(linkId));
  }
  hasHelloInFlight(linkId) { return this.hellos.has(linkId); }

  hasPendingPairingTokens() {
    this.pruneTokens();
    return this.tokens.size > 0;
  }

  pruneTokens() {
    const now = this.now();
    for (const [token, expiresAt] of this.tokens) if (expiresAt <= now) this.tokens.delete(token);
    for (const [nonce, expiresAt] of this.seenNonces) if (expiresAt <= now) this.seenNonces.delete(nonce);
    for (const [key, entry] of this.pairDenials) {
      if (now - entry.lastAt >= PAIR_DENIAL_RESET_MS && entry.until <= now) this.pairDenials.delete(key);
    }
  }

  recordNonce(nonce) {
    this.pruneTokens();
    if (this.seenNonces.has(nonce)) this.seenNonces.delete(nonce);
    while (this.seenNonces.size >= this.maxSeenNonces) {
      this.seenNonces.delete(this.seenNonces.keys().next().value);
    }
    this.seenNonces.set(nonce, this.now() + 2 * MAX_CLOCK_SKEW_MS);
  }

  pairSourceKeys(hello, link) {
    const keys = [];
    if (link?.source) keys.push(`ip:${link.source}`);
    if (hello?.deviceId) keys.push(`dev:${hello.deviceId}`);
    return keys;
  }

  isPairCoolingDown(hello, link) {
    this.pruneTokens();
    const now = this.now();
    for (const key of this.pairSourceKeys(hello, link)) {
      const entry = this.pairDenials.get(key);
      if (entry && entry.until > now) return true;
    }
    return false;
  }

  recordPairDenial(hello, link) {
    this.pruneTokens();
    const now = this.now();
    for (const key of this.pairSourceKeys(hello, link)) {
      const prev = this.pairDenials.get(key);
      const count = (prev?.count ?? 0) + 1;
      const delay = this.pairBackoffMs[Math.min(count - 1, this.pairBackoffMs.length - 1)] ?? 0;
      if (prev) this.pairDenials.delete(key);
      while (this.pairDenials.size >= MAX_PAIR_DENIALS) {
        this.pairDenials.delete(this.pairDenials.keys().next().value);
      }
      this.pairDenials.set(key, { count, until: now + delay, lastAt: now });
    }
  }

  clearPairDenial(hello, link) {
    for (const key of this.pairSourceKeys(hello, link)) {
      this.pairDenials.delete(key);
    }
  }

  isLinkVerified(link) {
    if (!link) return false;
    for (const session of this.sessions.values()) {
      if (session.link.id === link.id && session.verified) return true;
    }
    return false;
  }

  isAwaitingPair(link) {
    return Boolean(link && this.pairRequest?.linkId === link.id);
  }

  consumeToken(token) {
    this.pruneTokens();
    for (const [candidate, expiresAt] of this.tokens) {
      if (timingSafeEqualText(candidate, token) && expiresAt > this.now()) {
        this.tokens.delete(candidate);
        return true;
      }
    }
    return false;
  }

  listDevices() {
    return [...this.devices.values()].map((device) => {
      const live = [...this.sessions.values()].find((session) => session.deviceId === device.id && session.verified);
      return { ...device, link: live ? live.link.kind : null };
    });
  }

  revoke(deviceId) {
    const existed = this.devices.delete(deviceId);
    for (const [key, session] of this.sessions) {
      if (session.deviceId !== deviceId) continue;
      this.sessions.delete(key);
      if (!session.link.shared) session.link.close(4403, "revoked");
    }
    if (existed) this.onDevicesChanged(this.listDevices());
    this.onSessionsChanged(this.listDevices());
    return existed;
  }

  revokeSelf(session) {
    if (!session || !session.verified || typeof session.deviceId !== "string") return false;
    const live = this.sessions.get(`${session.link?.id}:${session.deviceId}`);
    if (live && live !== session) return false;
    return this.revoke(session.deviceId);
  }

  attach(link) {
    this.links.set(link.id, link);
    return {
      receive: (envelope) => this.receive(link, envelope),
      detach: () => this.detach(link),
    };
  }

  detach(link) {
    this.links.delete(link.id);
    if (this.pairRequest?.linkId === link.id) this.pairRequest.controller.abort();
    let changed = false;
    for (const [key, session] of this.sessions) {
      if (session.link.id === link.id) {
        this.sessions.delete(key);
        changed = true;
      }
    }
    if (changed) this.onSessionsChanged(this.listDevices());
  }

  dropPeer(link, deviceId) {
    if (this.sessions.delete(`${link.id}:${deviceId}`)) this.onSessionsChanged(this.listDevices());
  }

  async askToPair(hello, link) {
    if (!this.onPairRequest || !link || link.shared) return { ok: false, reason: "not-paired" };
    if (!this.links.has(link.id)) return { ok: false, reason: "rejected" };
    if (this.isPairCoolingDown(hello, link)) return { ok: false, reason: "rejected" };
    if (this.pairRequest) return { ok: false, reason: "busy" };
    if (this.devices.size >= MAX_DEVICES) return { ok: false, reason: "too-many-devices" };
    const controller = new AbortController();
    this.pairRequest = { linkId: link.id, controller };
    let approved = false;
    const withdrawn = new Promise((resolve) => controller.signal.addEventListener("abort", () => resolve(false), { once: true }));
    try {
      const code = await pairCheckCode(this.identity.publicKey, hello.publicKey);
      if (controller.signal.aborted) return { ok: false, reason: "rejected" };
      const asked = Promise.resolve(this.onPairRequest({ deviceId: hello.deviceId, name: hello.name || hello.deviceId.slice(0, 8), publicKey: hello.publicKey, code, link: link.kind, signal: controller.signal }));
      approved = (await Promise.race([asked, withdrawn])) === true;
    } catch {
      approved = false;
    } finally {
      if (this.pairRequest?.controller === controller) this.pairRequest = null;
    }
    if (controller.signal.aborted) return { ok: false, reason: "rejected" };
    if (!approved) {
      this.recordPairDenial(hello, link);
      return { ok: false, reason: "rejected" };
    }
    if (this.seenNonces.has(hello.nonce)) {
      this.stats.replayed++;
      return { ok: false, reason: "replayed" };
    }
    if (this.devices.has(hello.deviceId) || this.devices.size >= MAX_DEVICES) return { ok: false, reason: "too-many-devices" };
    this.recordNonce(hello.nonce);
    this.clearPairDenial(hello, link);
    this.askedDevices.add(hello.deviceId);
    return { ok: true, device: this.addDevice(hello) };
  }

  patchDevice(deviceId, patch) {
    const device = this.devices.get(deviceId);
    if (!device) return null;
    for (const [key, value] of Object.entries(patch)) {
      if (value === undefined) delete device[key];
      else device[key] = value;
    }
    this.onDevicesChanged(this.listDevices());
    return device;
  }

  addDevice(hello) {
    const name = hello.name || hello.deviceId.slice(0, 8);
    const prev = this.devices.get(hello.deviceId);
    const pairedName = prev?.pairedName ?? prev?.name;
    const renamed = Boolean(pairedName && pairedName !== name);
    const previousName = prev ? (prev.name !== name ? prev.name : prev.previousName) : undefined;
    const device = {
      id: hello.deviceId,
      name,
      publicKey: hello.publicKey,
      pairedAt: this.now(),
      lastSeenAt: this.now(),
      ...(renamed ? { pairedName, ...(previousName ? { previousName } : {}), renamedAt: this.now() } : {}),
    };
    this.devices.set(device.id, device);
    this.onDevicesChanged(this.listDevices());
    return device;
  }

  authorize(hello, link = null) {
    this.pruneTokens();
    if (this.seenNonces.has(hello.nonce)) {
      this.stats.replayed++;
      return { ok: false, reason: "replayed" };
    }
    const known = this.devices.get(hello.deviceId);
    if (hello.token !== undefined) {
      if (!this.consumeToken(hello.token)) return { ok: false, reason: "pairing-expired" };
      if (!known && this.devices.size >= MAX_DEVICES) return { ok: false, reason: "too-many-devices" };
      this.recordNonce(hello.nonce);
      this.clearPairDenial(hello, link);
      return { ok: true, device: this.addDevice(hello) };
    }
    if (!known && hello.request) return this.askToPair(hello, link);
    if (!known || !timingSafeEqualText(known.publicKey, hello.publicKey)) return { ok: false, reason: "not-paired" };
    this.recordNonce(hello.nonce);
    if (hello.name && hello.name !== known.name) {
      known.pairedName ??= known.name;
      known.previousName = known.name;
      known.renamedAt = this.now();
      known.name = hello.name;
      this.onDevicesChanged(this.listDevices());
    }
    return { ok: true, device: known };
  }

  async receive(link, envelope, from = envelope?.from) {
    if (handshakeKind(envelope) === "hello") return this.handleHello(link, envelope);
    const deviceId = link.shared ? from : this.directDevice(link);
    const session = deviceId ? this.sessions.get(`${link.id}:${deviceId}`) : undefined;
    if (!session) {
      this.stats.rejected++;
      return;
    }
    let message;
    try {
      message = await session.channel.open(envelope);
    } catch (error) {
      if (error?.code === "REPLAY") this.stats.replayed++;
      else this.stats.rejected++;
      return;
    }
    const device = this.devices.get(session.deviceId);
    if (!device) {
      this.sessions.delete(`${link.id}:${session.deviceId}`);
      return;
    }
    device.lastSeenAt = this.now();
    if (!session.verified) {
      session.verified = true;
      this.onSessionsChanged(this.listDevices());
    }
    if (session.closing) return;
    if (isRequest(message)) await this.handleRequest(session, message);
  }

  directDevice(link) {
    for (const session of this.sessions.values()) if (session.link.id === link.id) return session.deviceId;
    return null;
  }

  async handleHello(link, envelope) {
    const done = this.trackHello(link.id);
    try {
      await this.acceptHelloOn(link, envelope);
    } finally {
      done();
    }
  }

  async acceptHelloOn(link, envelope) {
    let result;
    try {
      result = await acceptHello({
        identity: this.identity,
        envelope,
        now: this.now(),
        authorize: (hello) => this.authorize(hello, link),
        welcome: { desktop: this.desktop, ...this.welcome() },
      });
    } catch (error) {
      this.stats.rejected++;
      if (!link.shared && error instanceof HandshakeError) link.close(4401, error.code);
      return;
    }
    const asked = result.ok && this.askedDevices.delete(result.deviceId);
    if (asked && !this.links.has(link.id)) {
      this.revoke(result.deviceId);
      return;
    }
    link.send(result.reply);
    if (!result.ok) {
      if (!link.shared) link.close(4403, result.reason);
      return;
    }
    if (!link.shared) for (const [key, session] of this.sessions) if (session.link.id === link.id) this.sessions.delete(key);
    this.sessions.set(`${link.id}:${result.deviceId}`, { deviceId: result.deviceId, link, channel: result.channel, verified: false, seq: ++this.sessionSeq, data: new Map() });
  }

  async handleRequest(session, request) {
    if (session.closing) return;
    const handler = Object.hasOwn(this.handlers, request.m) ? this.handlers[request.m] : null;
    let reply;
    const after = [];
    if (!handler) {
      reply = { t: "res", id: request.id, ok: false, e: createRpcError("UNKNOWN_METHOD", `unknown method ${request.m}`) };
    } else {
      try {
        const result = await handler(request.p ?? {}, {
          deviceId: session.deviceId,
          session,
          gateway: this,
          afterReply: (fn) => {
            if (typeof fn === "function") after.push(fn);
          },
        });
        reply = { t: "res", id: request.id, ok: true, r: result ?? null };
      } catch (error) {
        reply = { t: "res", id: request.id, ok: false, e: createRpcError(error?.code ?? "FAILED", error?.message ?? String(error)) };
      }
    }
    await this.sendTo(session, reply);
    for (const fn of after) await fn();
  }

  async sendTo(session, message) {
    if (!this.devices.has(session.deviceId)) return false;
    const envelope = await session.channel.seal(message, session.link.shared ? { to: session.deviceId } : {});
    session.link.send(envelope);
    return true;
  }

  async emit(event, data, filter = () => true) {
    const targets = [...this.sessions.values()].filter((session) => session.verified && filter(session));
    await Promise.all(targets.map((session) => this.sendTo(session, { t: "evt", n: event, d: data })));
    return targets.length;
  }

  activeSessions() {
    return [...this.sessions.values()].filter((session) => session.verified);
  }
}
