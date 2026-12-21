import { createHello, finishHello, handshakeKind, HandshakeError } from "./handshake.mjs";
import { createPairNonce, pairCommit, runPhonePairing } from "./pairSas.mjs";
import { raceLinks } from "./race.mjs";
import { RpcClient, RpcError } from "./rpc.mjs";

export const HANDSHAKE_TIMEOUT_MS = 8000;
export const PAIR_REQUEST_TIMEOUT_MS = 75_000;
const DRAIN_TIMEOUT_MS = 500;
const MAX_PENDING_HELLOS = 8;

function parse(data) {
  if (typeof data !== "string") return null;
  try {
    const value = JSON.parse(data);
    return value && typeof value === "object" && !Array.isArray(value) ? value : null;
  } catch {
    return null;
  }
}

function desktopGone(message, desktopId) {
  if (message?.type === "peer-left") return message.deviceId === desktopId;
  return message?.type === "error" && message.code === "PEER_NOT_FOUND" && message.to === desktopId;
}

export function dialWebSocket(candidate, signal, { WebSocketImpl = globalThis.WebSocket, deviceId, desktopId }) {
  return new Promise((resolve, reject) => {
    if (!WebSocketImpl) {
      reject(new Error("WebSocket is not available"));
      return;
    }
    const ws = new WebSocketImpl(candidate.url);
    let settled = false;
    const stop = () => {
      settled = true;
      signal?.removeEventListener?.("abort", onAbort);
      ws.onopen = ws.onmessage = ws.onerror = ws.onclose = null;
    };
    const fail = (reason) => {
      if (settled) return;
      stop();
      try {
        ws.close();
      } catch {
        reject(new Error(reason));
        return;
      }
      reject(new Error(reason));
    };
    const onAbort = () => fail("aborted");
    signal?.addEventListener?.("abort", onAbort);
    ws.onopen = () => {
      const join = { type: "join", roomId: candidate.room ?? desktopId, deviceId, role: "mobile" };
      if (candidate.accessCode) join.accessCode = candidate.accessCode;
      ws.send(JSON.stringify(join));
    };
    ws.onmessage = (event) => {
      const message = parse(event.data);
      if (message?.type === "joined") {
        stop();
        resolve({ kind: candidate.kind, url: candidate.url, ws, peers: message.peers ?? [] });
      } else if (message?.type === "error") {
        fail(message.code ?? "relay error");
      }
    };
    ws.onerror = () => fail("socket error");
    ws.onclose = (event) => fail(`closed ${event?.code ?? ""}`.trim());
  });
}

export class MobileClient {
  constructor({ identity, deviceId, deviceName, desktop, WebSocketImpl = globalThis.WebSocket, schedule = setTimeout, cancel = clearTimeout, handshakeTimeoutMs = HANDSHAKE_TIMEOUT_MS }) {
    this.identity = identity;
    this.deviceId = deviceId;
    this.deviceName = deviceName;
    this.desktop = desktop;
    this.WebSocketImpl = WebSocketImpl;
    this.schedule = (run, ms) => schedule(run, ms);
    this.cancel = (timer) => cancel(timer);
    this.handshakeTimeoutMs = handshakeTimeoutMs;
    this.link = null;
    this.draining = false;
    this.cancelDrain = null;
    this.pending = null;
    this.generation = 0;
    this.channel = null;
    this.welcome = null;
    this.closeListeners = new Set();
    this.rpc = new RpcClient({ send: (message) => this.sendSecure(message), schedule, cancel });
  }

  async connect(candidates, { pairingToken, pairRequest = false, confirmCode, dial, directTimeoutMs, overallTimeoutMs } = {}) {
    if (pairRequest && typeof confirmCode !== "function") throw new HandshakeError("BAD_OPTIONS", "a pair request needs confirmCode");
    this.close();
    const generation = this.generation;
    const pairNonce = pairRequest ? createPairNonce() : null;
    const commit = pairNonce ? await pairCommit("phone", this.identity.publicKey, pairNonce) : undefined;
    const opener = dial ?? ((candidate, signal) => dialWebSocket(candidate, signal, { WebSocketImpl: this.WebSocketImpl, deviceId: this.deviceId, desktopId: this.desktop.id }));
    const won = await raceLinks(candidates, {
      dial: opener,
      close: (link) => link.ws.close(),
      directTimeoutMs,
      overallTimeoutMs,
      schedule: this.schedule,
      cancel: this.cancel,
    });
    if (generation !== this.generation) {
      won.link.ws.close();
      throw new HandshakeError("CLOSED", "client closed");
    }
    this.pending = won.link;
    try {
      await this.handshake(won.link, pairingToken, commit);
    } catch (error) {
      won.link.ws.close();
      throw error;
    } finally {
      if (this.pending === won.link) this.pending = null;
    }
    if (pairNonce) {
      try {
        const paired = await runPhonePairing(this, { nonce: pairNonce, confirmCode, timeoutMs: PAIR_REQUEST_TIMEOUT_MS });
        this.welcome = paired.welcome;
        return { kind: won.kind, url: won.url, welcome: this.welcome, checkCode: paired.code };
      } catch (error) {
        if (generation === this.generation) this.close();
        throw error;
      }
    }
    return { kind: won.kind, url: won.url, welcome: this.welcome };
  }

  handshake(link, pairingToken, pairCommit) {
    return new Promise((resolve, reject) => {
      const ws = link.ws;
      const states = [];
      let finished = false;
      let replyChain = Promise.resolve();
      let pendingReplies = 0;
      let sentHello = null;
      let helloSeq = 0;
      let sentSeq = 0;
      let missedSeq = 0;
      let closedEvent = null;
      const timer = this.schedule(() => done(new HandshakeError("TIMEOUT", "desktop did not answer")), this.handshakeTimeoutMs);
      const done = (error, result) => {
        if (finished) return;
        finished = true;
        this.cancel(timer);
        if (error) {
          ws.onmessage = ws.onclose = null;
          reject(error);
          return;
        }
        this.attach(link, result);
        resolve();
      };
      const sendHello = () => {
        const seq = ++helloSeq;
        createHello({ identity: this.identity, desktop: this.desktop, deviceId: this.deviceId, deviceName: this.deviceName, pairingToken, pairCommit })
          .then((made) => {
            if (finished || pendingReplies > 0 || seq !== helloSeq || closedEvent || (typeof ws.readyState === "number" && ws.readyState >= 2)) return;
            states.push({ seq, state: made.state });
            while (states.length > MAX_PENDING_HELLOS) states.shift();
            sentHello = JSON.stringify(made.envelope);
            sentSeq = seq;
            missedSeq = 0;
            ws.send(sentHello);
          })
          .catch((error) => done(error));
      };
      const verifyReply = async (message) => {
        try {
          if (finished) return;
          const snapshot = [...states];
          let latestError = null;
          for (let i = snapshot.length - 1; i >= 0; i -= 1) {
            const entry = snapshot[i];
            const isLatest = i === snapshot.length - 1;
            try {
              const result = await finishHello(entry.state, message);
              if (finished) return;
              if (closedEvent || (typeof ws.readyState === "number" && ws.readyState >= 2)) {
                done(new HandshakeError("CLOSED", `link closed ${closedEvent?.code ?? ""}`.trim()));
                return;
              }
              done(null, result);
              return;
            } catch (error) {
              if (isLatest) latestError = error;
              if (error instanceof HandshakeError && error.code === "DENIED") {
                const idx = states.indexOf(entry);
                if (idx >= 0) states.splice(idx, 1);
                if (isLatest) done(error);
                return;
              }
            }
          }
          if (latestError) done(latestError);
        } finally {
          pendingReplies -= 1;
        }
      };
      ws.onmessage = (event) => {
        const message = parse(event.data);
        if (link.kind === "relay" && message?.type === "error" && typeof message.code === "string") {
          if (message.code === "PEER_NOT_FOUND") {
            if (message.to === this.desktop.id && sentSeq > 0 && sentSeq === helloSeq) missedSeq = sentSeq;
            return;
          }
          done(new HandshakeError(message.code, message.code));
          return;
        }
        if (sentHello && sentSeq === helloSeq && pendingReplies === 0 && link.kind === "relay" && message?.type === "peer-joined" && message.deviceId === this.desktop.id) {
          if (missedSeq === sentSeq) {
            missedSeq = 0;
            ws.send(sentHello);
          } else {
            sendHello();
          }
          return;
        }
        if (states.length === 0 || message?.type !== "cipher" || !["welcome", "denied"].includes(handshakeKind(message))) return;
        pendingReplies += 1;
        replyChain = replyChain.then(
          () => verifyReply(message),
          () => verifyReply(message),
        );
      };
      ws.onclose = (event) => {
        closedEvent = event ?? {};
        const closed = () => done(new HandshakeError("CLOSED", `link closed ${event?.code ?? ""}`.trim()));
        if (pendingReplies > 0) void replyChain.then(closed, closed);
        else closed();
      };
      sendHello();
    });
  }

  attach(link, { channel, welcome }) {
    this.link = link;
    this.draining = false;
    this.cancelDrain = null;
    this.channel = channel;
    this.welcome = welcome;
    let opening = Promise.resolve();
    let pendingOpens = 0;
    const dropAfterOpening = (error, closeSocket = true) => {
      link.ws.onmessage = null;
      link.ws.onclose = null;
      if (closeSocket) link.ws.close();
      if (this.link !== link) return;
      if (pendingOpens === 0) {
        this.dropLink(error);
        return;
      }
      this.draining = true;
      let settled = false;
      const finish = () => {
        if (settled) return;
        cancelTimer();
        if (this.link === link) this.dropLink(error);
      };
      const timer = this.schedule(finish, DRAIN_TIMEOUT_MS);
      const cancelTimer = () => {
        if (settled) return;
        settled = true;
        this.cancel(timer);
        if (this.cancelDrain === cancelTimer) this.cancelDrain = null;
      };
      this.cancelDrain = cancelTimer;
      void opening.then(finish, finish);
    };
    link.ws.onmessage = (event) => {
      const message = parse(event.data);
      if (link.kind === "relay" && desktopGone(message, this.desktop.id)) {
        dropAfterOpening(new RpcError("DISCONNECTED", "desktop left the relay"));
        return;
      }
      if (link.kind === "relay" && message?.type === "error" && typeof message.code === "string" && message.code !== "PEER_NOT_FOUND") {
        dropAfterOpening(new RpcError(message.code, message.code));
        return;
      }
      if (message?.type !== "cipher" || (message.from && message.from !== this.desktop.id)) return;
      pendingOpens += 1;
      const openOne = async () => {
        try {
          const plain = await channel.open(message);
          this.rpc.handle(plain);
        } catch {
          return;
        } finally {
          pendingOpens -= 1;
        }
      };
      opening = opening.then(openOne, openOne);
    };
    link.ws.onclose = () => {
      dropAfterOpening(new RpcError("DISCONNECTED", "link closed"), false);
    };
    this.sendSecure({ t: "ready" }).catch(() => undefined);
  }

  async sendSecure(message) {
    const { link, channel } = this;
    if (!channel || !link || this.draining) throw new RpcError("DISCONNECTED", "not connected");
    const envelope = await channel.seal(message, link.kind === "relay" ? { to: this.desktop.id } : {});
    if (this.link !== link || this.draining) throw new RpcError("DISCONNECTED", "link closed");
    link.ws.send(JSON.stringify(envelope));
  }

  request(method, params, options) {
    return this.rpc.request(method, params, options);
  }

  on(event, listener) {
    return this.rpc.on(event, listener);
  }

  onClose(listener) {
    this.closeListeners.add(listener);
    return () => this.closeListeners.delete(listener);
  }

  dropLink(error) {
    if (!this.link) return;
    this.cancelDrain?.();
    this.cancelDrain = null;
    this.draining = false;
    this.link = null;
    this.channel = null;
    this.rpc.failAll(error);
    for (const listener of this.closeListeners) listener(error);
  }

  get connected() {
    return Boolean(this.link && !this.draining);
  }

  close() {
    this.generation++;
    const pending = this.pending;
    this.pending = null;
    pending?.ws.close();
    const link = this.link;
    if (!link) return;
    link.ws.onclose = null;
    this.dropLink(new RpcError("CLOSED", "client closed"));
    link.ws.close();
  }
}
