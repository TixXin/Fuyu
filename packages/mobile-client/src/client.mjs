import { createHello, finishHello, handshakeKind, HandshakeError } from "./handshake.mjs";
import { raceLinks } from "./race.mjs";
import { RpcClient, RpcError } from "./rpc.mjs";

export const HANDSHAKE_TIMEOUT_MS = 8000;
export const PAIR_REQUEST_TIMEOUT_MS = 75_000;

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
    this.pending = null;
    this.generation = 0;
    this.channel = null;
    this.welcome = null;
    this.closeListeners = new Set();
    this.rpc = new RpcClient({ send: (message) => this.sendSecure(message), schedule, cancel });
  }

  async connect(candidates, { pairingToken, pairRequest = false, dial, directTimeoutMs, overallTimeoutMs } = {}) {
    this.close();
    const generation = this.generation;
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
      await this.handshake(won.link, pairingToken, pairRequest);
    } catch (error) {
      won.link.ws.close();
      throw error;
    } finally {
      if (this.pending === won.link) this.pending = null;
    }
    return { kind: won.kind, url: won.url, welcome: this.welcome };
  }

  handshake(link, pairingToken, request = false) {
    return new Promise((resolve, reject) => {
      const ws = link.ws;
      let state = null;
      let finished = false;
      let inflight = null;
      let hello = null;
      let helloSeq = 0;
      let helloMissedDesktop = false;
      let closedEvent = null;
      const timer = this.schedule(() => done(new HandshakeError("TIMEOUT", "desktop did not answer")), request ? PAIR_REQUEST_TIMEOUT_MS : this.handshakeTimeoutMs);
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
        helloMissedDesktop = false;
        createHello({ identity: this.identity, desktop: this.desktop, deviceId: this.deviceId, deviceName: this.deviceName, pairingToken, request })
          .then((made) => {
            if (finished || inflight || seq !== helloSeq || closedEvent || (typeof ws.readyState === "number" && ws.readyState >= 2)) return;
            state = made.state;
            hello = JSON.stringify(made.envelope);
            ws.send(hello);
          })
          .catch((error) => done(error));
      };
      ws.onmessage = (event) => {
        const message = parse(event.data);
        if (link.kind === "relay" && message?.type === "error" && typeof message.code === "string") {
          if (message.code === "PEER_NOT_FOUND") {
            if (message.to === this.desktop.id) helloMissedDesktop = true;
            return;
          }
          done(new HandshakeError(message.code, message.code));
          return;
        }
        if (hello && !inflight && link.kind === "relay" && message?.type === "peer-joined" && message.deviceId === this.desktop.id) {
          if (helloMissedDesktop) {
            helloMissedDesktop = false;
            ws.send(hello);
          } else {
            sendHello();
          }
          return;
        }
        if (!state || message?.type !== "cipher" || !["welcome", "denied"].includes(handshakeKind(message))) return;
        inflight = finishHello(state, message).then(
          (result) => {
            if (closedEvent || (typeof ws.readyState === "number" && ws.readyState >= 2)) {
              done(new HandshakeError("CLOSED", `link closed ${closedEvent?.code ?? ""}`.trim()));
              return;
            }
            done(null, result);
          },
          (error) => done(error),
        );
      };
      ws.onclose = (event) => {
        closedEvent = event ?? {};
        const closed = () => done(new HandshakeError("CLOSED", `link closed ${event?.code ?? ""}`.trim()));
        if (inflight) inflight.then(closed, () => undefined);
        else closed();
      };
      sendHello();
    });
  }

  attach(link, { channel, welcome }) {
    this.link = link;
    this.channel = channel;
    this.welcome = welcome;
    let opening = Promise.resolve();
    let pendingOpens = 0;
    const dropAfterOpening = (error) => {
      link.ws.onmessage = null;
      link.ws.onclose = null;
      link.ws.close();
      if (pendingOpens === 0) {
        if (this.link === link) this.dropLink(error);
        return;
      }
      void opening.then(() => {
        if (this.link === link) this.dropLink(error);
      });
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
      opening = opening.then(() =>
        channel
          .open(message)
          .then((plain) => this.rpc.handle(plain), () => undefined)
          .finally(() => {
            pendingOpens -= 1;
          }),
      );
    };
    link.ws.onclose = () => {
      void opening.then(() => {
        if (this.link === link) this.dropLink(new RpcError("DISCONNECTED", "link closed"));
      });
    };
    this.sendSecure({ t: "ready" }).catch(() => undefined);
  }

  async sendSecure(message) {
    const { link, channel } = this;
    if (!channel || !link) throw new RpcError("DISCONNECTED", "not connected");
    const envelope = await channel.seal(message, link.kind === "relay" ? { to: this.desktop.id } : {});
    if (this.link !== link) throw new RpcError("DISCONNECTED", "link closed");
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
    this.link = null;
    this.channel = null;
    this.rpc.failAll(error);
    for (const listener of this.closeListeners) listener(error);
  }

  get connected() {
    return Boolean(this.link);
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
