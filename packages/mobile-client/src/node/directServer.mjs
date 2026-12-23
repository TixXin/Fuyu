import { createServer } from "node:http";
import { guardSocket, parseRequestUrl, upgrade } from "./wsServer.mjs";

const ID_PATTERN = /^[A-Za-z0-9_-]{8,128}$/;
const JOIN_TIMEOUT_MS = 10_000;
const HANDSHAKE_TIMEOUT_MS = 10_000;
const HEARTBEAT_MS = 30_000;
const MAX_CONNECTIONS = 16;

function parse(text) {
  try {
    const value = JSON.parse(text);
    return value && typeof value === "object" && !Array.isArray(value) ? value : null;
  } catch {
    return null;
  }
}

function canonicalSource(address) {
  return String(address ?? "").trim().replace(/^::ffff:/i, "").split("%")[0].toLowerCase();
}

export function linkKind(remote) {
  return isTailscaleAddress(remote ?? "") ? "tailscale" : "lan";
}

export function isTailscaleAddress(address) {
  const parts = String(address).replace(/^::ffff:/, "").split(".").map(Number);
  if (parts.length === 4 && parts.every((part) => Number.isInteger(part) && part >= 0 && part <= 255)) {
    return parts[0] === 100 && parts[1] >= 64 && parts[1] <= 127;
  }
  return /^fd7a:115c:a1e0:/i.test(String(address));
}

export function startDirectServer({ gateway, desktopId, host = "0.0.0.0", port = 0, maxFrameBytes = 262_144, joinTimeoutMs = JOIN_TIMEOUT_MS, handshakeTimeoutMs = HANDSHAKE_TIMEOUT_MS, schedule = setInterval, cancel = clearInterval, setTimer = setTimeout, clearTimer = clearTimeout }) {
  const sockets = new Set();
  let nextId = 1;
  const server = createServer((req, res) => {
    if (res.destroyed || res.writableEnded) return;
    res.writeHead(req.url === "/healthz" ? 200 : 404, { "content-type": "application/json", "cache-control": "no-store" });
    res.end(req.url === "/healthz" ? JSON.stringify({ ok: true, service: "fuyu-mobile-bridge" }) : "{}");
  });

  server.on("connection", guardSocket);
  server.on("clientError", (_err, socket) => {
    guardSocket(socket);
    if (!socket.destroyed) socket.destroy();
  });

  server.on("upgrade", (req, socket, head) => {
    guardSocket(socket);
    const url = parseRequestUrl(req.url);
    if (!url || url.pathname !== "/ws" || url.search || sockets.size >= MAX_CONNECTIONS) {
      if (!socket.destroyed && socket.writable) {
        const status = !url ? "400 Bad Request" : sockets.size >= MAX_CONNECTIONS ? "503 Service Unavailable" : "404 Not Found";
        socket.end(`HTTP/1.1 ${status}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n`);
      }
      return;
    }
    const ws = upgrade(req, socket, head, { maxFrameBytes });
    if (!ws) return;
    sockets.add(ws);
    const link = {
      id: `direct-${nextId++}`,
      kind: linkKind(req.socket.remoteAddress),
      source: canonicalSource(req.socket.remoteAddress),
      shared: false,
      send: (envelope) => ws.sendText(JSON.stringify(envelope)),
      close: (code, reason) => ws.close(code, reason),
    };
    let attached = null;
    let handshakeTimer = null;
    let extendedForSession = false;
    const armHandshakeTimer = () => {
      clearTimer(handshakeTimer);
      handshakeTimer = setTimer(() => {
        if (typeof gateway.isLinkVerified === "function" ? gateway.isLinkVerified(link) : true) return;
        if (gateway.isAwaitingPair?.(link) || gateway.hasHelloInFlight?.(link.id)) {
          armHandshakeTimer();
          return;
        }
        ws.close(4408, "handshake timeout");
      }, handshakeTimeoutMs);
    };
    const joinTimer = setTimer(() => ws.close(4408, "join timeout"), joinTimeoutMs);
    ws.on("text", (text) => {
      const message = parse(text);
      if (!message) return ws.close(4400, "bad json");
      if (!attached) {
        if (message.type !== "join" || message.role !== "mobile" || !ID_PATTERN.test(message.deviceId ?? "") || !(desktopId === null ? ID_PATTERN.test(message.roomId ?? "") : message.roomId === desktopId)) {
          return ws.close(4400, "join required");
        }
        clearTimer(joinTimer);
        attached = gateway.attach(link);
        armHandshakeTimer();
        ws.sendText(JSON.stringify({ type: "joined", deviceId: message.deviceId, role: "mobile", peers: [{ deviceId: message.roomId, role: "desktop" }] }));
        return undefined;
      }
      if (message.type === "ping") return ws.sendText(JSON.stringify({ type: "pong", ts: Date.now() }));
      if (message.type === "cipher") {
        void Promise.resolve(attached.receive(message)).then(() => {
          if (ws.closed) return;
          if (typeof gateway.isLinkVerified === "function" && gateway.isLinkVerified(link)) {
            clearTimer(handshakeTimer);
            extendedForSession = false;
            return;
          }
          if (!extendedForSession && typeof gateway.directDevice === "function" && gateway.directDevice(link)) {
            extendedForSession = true;
            armHandshakeTimer();
          }
        });
      }
      return undefined;
    });
    ws.on("close", () => {
      clearTimer(joinTimer);
      clearTimer(handshakeTimer);
      sockets.delete(ws);
      try {
        attached?.detach();
      } catch {
        socket.destroy();
      }
    });
  });

  const heartbeat = schedule(() => {
    for (const ws of sockets) {
      if (!ws.alive) ws.close(1001, "heartbeat timeout");
      else ws.ping();
    }
  }, HEARTBEAT_MS);
  heartbeat?.unref?.();

  const ready = new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(port, host, () => {
      server.off("error", reject);
      resolve(server.address().port);
    });
  });

  return {
    ready,
    connections: () => sockets.size,
    close: () => new Promise((resolve) => {
      cancel(heartbeat);
      server.close(() => resolve());
      for (const ws of [...sockets]) {
        try {
          ws.close(1001, "bridge stopped");
        } catch {
          ws.socket.destroy();
        }
      }
      server.closeAllConnections?.();
    }),
  };
}
