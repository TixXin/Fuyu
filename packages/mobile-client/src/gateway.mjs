import { acceptHello, handshakeKind, HandshakeError, MAX_CLOCK_SKEW_MS } from "./handshake.mjs";
import { randomBytes, timingSafeEqualText } from "./crypto.mjs";
import { toBase64Url } from "./encoding.mjs";
import { PAIRING_TTL_MS } from "./pairing.mjs";
import { MAX_DEVICES, PairRequests } from "./pairRequest.mjs";
import { createRpcError, isRequest } from "./rpc.mjs";

export { DEFAULT_PAIR_BACKOFF_MS } from "./pairRequest.mjs";

const MAX_PENDING_TOKENS = 4;
export const MAX_SEEN_NONCES = 4096;

export class DesktopGateway {
  constructor({ identity, desktop, devices = [], handlers = {}, welcome = () => ({}), now = () => Date.now(), onDevicesChanged = () => {}, onSessionsChanged = () => {}, onPairRequest = null, onOutdatedPairRequest = null, refuse = null, maxSeenNonces = MAX_SEEN_NONCES, pairBackoffMs, pairWindowMs }) {
    this.identity = identity;
    this.desktop = desktop;
    this.devices = new Map(devices.map((device) => [device.id, { ...device }]));
    this.handlers = handlers;
    this.refuse = refuse;
    this.welcome = welcome;
    this.now = now;
    this.onDevicesChanged = onDevicesChanged;
    this.onSessionsChanged = onSessionsChanged;
    this.hellos = new Map();
    this.maxSeenNonces = Math.max(1, maxSeenNonces);
    this.pairs = new PairRequests(this, { onPairRequest, onOutdatedPairRequest, pairBackoffMs, pairWindowMs });
    this.tokens = new Map();
    this.seenNonces = new Map();
    this.sessions = new Map();
    this.arrivals = new Map();
    this.opening = new Map();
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
    this.pairs.prune(now);
  }

  get pairRequest() {
    return this.pairs.current;
  }

  recordNonce(nonce) {
    this.pruneTokens();
    if (this.seenNonces.has(nonce)) this.seenNonces.delete(nonce);
    while (this.seenNonces.size >= this.maxSeenNonces) {
      this.seenNonces.delete(this.seenNonces.keys().next().value);
    }
    this.seenNonces.set(nonce, this.now() + 2 * MAX_CLOCK_SKEW_MS);
  }

  isLinkVerified(link) {
    if (!link) return false;
    for (const session of this.sessions.values()) {
      if (session.link.id === link.id && session.verified) return true;
    }
    return false;
  }

  isAwaitingPair(link) {
    return this.pairs.isAwaiting(link);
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
    this.dropArrivals((session) => session.deviceId === deviceId);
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
    this.pairs.abortFor(link);
    let changed = false;
    for (const [key, session] of this.sessions) {
      if (session.link.id === link.id) {
        this.sessions.delete(key);
        changed = true;
      }
    }
    this.dropArrivals((session) => session.link.id === link.id);
    if (changed) this.onSessionsChanged(this.listDevices());
  }

  dropArrivals(matches) {
    for (const [key, session] of this.arrivals) if (matches(session)) this.arrivals.delete(key);
  }

  dropPeer(link, deviceId) {
    this.arrivals.delete(`${link.id}:${deviceId}`);
    if (this.sessions.delete(`${link.id}:${deviceId}`)) this.onSessionsChanged(this.listDevices());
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

  dropPendingPairs(deviceId) {
    for (const [key, session] of this.sessions) {
      if (session.deviceId !== deviceId || !session.pairing) continue;
      this.sessions.delete(key);
      session.pairing.controller.abort();
      if (!session.link.shared) session.link.close(4403, "replaced");
    }
  }

  addDevice(hello) {
    this.dropPendingPairs(hello.deviceId);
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
    if (this.refuse) return { ok: false, reason: this.refuse };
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
      this.pairs.clearDenial(hello, link);
      return known ? { ok: true, device: known, joining: hello } : { ok: true, device: this.addDevice(hello) };
    }
    if (!known && hello.request) return this.pairs.begin(hello, link);
    if (!known || !timingSafeEqualText(known.publicKey, hello.publicKey)) return { ok: false, reason: "not-paired" };
    this.recordNonce(hello.nonce);
    return { ok: true, device: known };
  }

  renameDevice(device, name) {
    if (!name || name === device.name) return;
    device.pairedName ??= device.name;
    device.previousName = device.name;
    device.renamedAt = this.now();
    device.name = name;
    this.onDevicesChanged(this.listDevices());
  }

  async receive(link, envelope, from = envelope?.from) {
    if (handshakeKind(envelope) === "hello") return this.handleHello(link, envelope);
    const deviceId = link.shared ? from : this.directDevice(link);
    const opened = deviceId ? await this.openInTurn(`${link.id}:${deviceId}`, envelope) : null;
    if (!opened) {
      if (!deviceId) this.stats.rejected++;
      return;
    }
    const { session, message } = opened;
    if (session.pairing) {
      if (isRequest(message)) await this.pairs.handle(session, message);
      return;
    }
    if (session.joining) {
      const joined = session.joining;
      session.joining = null;
      if (this.devices.has(session.deviceId)) this.addDevice(joined);
    }
    const device = this.devices.get(session.deviceId);
    if (!device || !timingSafeEqualText(device.publicKey, session.publicKey)) {
      this.sessions.delete(`${link.id}:${session.deviceId}`);
      if (!link.shared) link.close(4403, "not-paired");
      return;
    }
    device.lastSeenAt = this.now();
    if (!session.verified) {
      session.verified = true;
      this.renameDevice(device, session.name);
      this.onSessionsChanged(this.listDevices());
    }
    if (session.closing) return;
    if (isRequest(message)) await this.handleRequest(session, message);
  }

  async openInTurn(key, envelope) {
    const turn = (this.opening.get(key) ?? Promise.resolve()).then(() => this.openNext(key, envelope));
    this.opening.set(key, turn);
    try {
      return await turn;
    } finally {
      if (this.opening.get(key) === turn) this.opening.delete(key);
    }
  }

  async openNext(key, envelope) {
    const session = this.sessions.get(key);
    if (!session) {
      this.stats.rejected++;
      return null;
    }
    try {
      return { session, message: await session.channel.open(envelope) };
    } catch (error) {
      const arrival = this.arrivals.get(key);
      const message = arrival ? await arrival.channel.open(envelope).catch(() => undefined) : undefined;
      if (message !== undefined && this.arrivals.get(key) === arrival) {
        this.arrivals.delete(key);
        this.sessions.set(key, arrival);
        return { session: arrival, message };
      }
      if (error?.code === "REPLAY") this.stats.replayed++;
      else this.stats.rejected++;
      return null;
    }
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
        welcome: (decision) => ({ desktop: this.desktop, ...(decision.pending ? decision.welcome : this.welcome()) }),
      });
    } catch (error) {
      this.stats.rejected++;
      if (!link.shared && error instanceof HandshakeError) link.close(4401, error.code);
      return;
    }
    const pairing = result.ok ? result.pending ?? null : null;
    if (pairing && (!this.links.has(link.id) || pairing.controller.signal.aborted)) {
      pairing.controller.abort();
      return;
    }
    link.send(result.reply);
    if (!result.ok) {
      if (!link.shared) link.close(4403, result.reason);
      return;
    }
    if (!link.shared) {
      for (const [key, session] of this.sessions) {
        if (session.link.id !== link.id) continue;
        this.sessions.delete(key);
        session.pairing?.controller.abort();
      }
    }
    const session = { deviceId: result.deviceId, publicKey: result.publicKey, name: result.name, link, channel: result.channel, verified: false, seq: ++this.sessionSeq, data: new Map(), pairing, joining: result.joining ?? null };
    if (pairing) pairing.session = session;
    const key = `${link.id}:${result.deviceId}`;
    if (this.sessions.get(key)?.verified) this.arrivals.set(key, session);
    else this.sessions.set(key, session);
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
    const device = this.devices.get(session.deviceId);
    if (session.pairing || !device || !timingSafeEqualText(device.publicKey, session.publicKey)) return false;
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
