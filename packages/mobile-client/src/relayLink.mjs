import { createRoomProof } from "./roomProof.mjs";

const MIN_BACKOFF_MS = 1000;
const MAX_BACKOFF_MS = 30_000;
const PING_MS = 25_000;

function parse(data) {
  if (typeof data !== "string") return null;
  try {
    const value = JSON.parse(data);
    return value && typeof value === "object" && !Array.isArray(value) ? value : null;
  } catch {
    return null;
  }
}

export function connectDesktopRelay({ gateway, url, room, roomSecret, linkId, desktopId, accessCode, authToken, now = () => Date.now(), WebSocketImpl = globalThis.WebSocket, schedule = setTimeout, cancel = clearTimeout, onStatus = () => {} }) {
  let ws = null;
  let attached = null;
  let stopped = false;
  let backoff = MIN_BACKOFF_MS;
  let retryTimer = null;
  let pingTimer = null;
  let status = { state: "connecting", error: null };
  const link = {
    id: linkId ?? `relay:${room}`,
    kind: "relay",
    shared: true,
    send: (envelope) => ws?.send(JSON.stringify(envelope)),
    close: () => undefined,
  };

  const report = (next) => {
    status = { ...status, ...next };
    onStatus(status);
  };

  const keepAlive = () => {
    pingTimer = schedule(() => {
      if (attached) ws?.send(JSON.stringify({ type: "ping", ts: Date.now() }));
      keepAlive();
    }, PING_MS);
  };

  const drop = () => {
    if (pingTimer) cancel(pingTimer);
    pingTimer = null;
    attached?.detach();
    attached = null;
  };

  const retry = () => {
    if (stopped) return;
    retryTimer = schedule(open, backoff);
    backoff = Math.min(backoff * 2, MAX_BACKOFF_MS);
  };

  function open() {
    retryTimer = null;
    if (stopped) return;
    report({ state: "connecting" });
    let current;
    try {
      current = new WebSocketImpl(url);
      ws = current;
    } catch (error) {
      report({ state: "error", error: error?.message ?? "invalid relay address" });
      retry();
      return;
    }
    current.onopen = () => {
      void (async () => {
        const join = { type: "join", roomId: room, deviceId: desktopId, role: "desktop" };
        if (accessCode) join.accessCode = accessCode;
        if (authToken) join.authToken = authToken;
        if (roomSecret) {
          join.roomProof = await createRoomProof({ roomSecret, roomId: room, deviceId: desktopId, now: now() });
        }
        if (stopped || ws !== current) return;
        current.send(JSON.stringify(join));
      })().catch((error) => {
        if (stopped || ws !== current) return;
        report({ state: "error", error: error?.message ?? "room proof failed" });
        try {
          current.close();
        } catch {
          return;
        }
      });
    };
    ws.onmessage = (event) => {
      const message = parse(event.data);
      if (!message) return;
      if (message.type === "joined") {
        backoff = MIN_BACKOFF_MS;
        attached = gateway.attach(link);
        keepAlive();
        report({ state: "online", error: null });
      } else if (message.type === "cipher" && attached) {
        void attached.receive(message);
      } else if (message.type === "peer-left" && typeof message.deviceId === "string") {
        gateway.dropPeer(link, message.deviceId);
      } else if (message.type === "error") {
        report({ state: "error", error: message.code ?? "relay error" });
      }
    };
    ws.onerror = () => undefined;
    ws.onclose = () => {
      drop();
      if (stopped) return;
      if (status.state !== "error") report({ state: "offline" });
      retry();
    };
  }

  open();

  return {
    status: () => status,
    close() {
      stopped = true;
      if (retryTimer) cancel(retryTimer);
      drop();
      if (ws) {
        ws.onclose = null;
        ws.close();
      }
      report({ state: "stopped" });
    },
  };
}
