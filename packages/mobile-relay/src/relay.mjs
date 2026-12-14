import { createServer } from 'node:http';
import { createAuthenticator } from './auth.mjs';
import { loadConfig } from './config.mjs';
import { parseRequestUrl, rejectBadTarget, resolveClientIp, sendJson } from './http.mjs';
import { CLOSE_CODE, PROTOCOL_VERSION, parseJsonMessage, validateCipherEnvelope, validateJoinMessage } from './protocol.mjs';
import { createPushGateway } from './pushGateway.mjs';
import { createMetrics, createMetricsServer, renderPrometheus } from './metrics.mjs';
import { RateLimiter } from './rateLimit.mjs';
import { RoomRegistry } from './rooms.mjs';
import { OPCODE, guardSocket, rejectUpgrade, upgradeWebSocket } from './ws.mjs';

const SERVICE_VERSION = '0.1.0';
const MAX_SOFT_REJECTS = 64;
const FORBIDDEN_QUERY_PARAMS = ['roomId', 'room', 'token', 'authToken', 'accessCode', 'secret'];

export function createRelayServer(options = {}) {
  const config = loadConfig(options.env ?? process.env, options.config ?? {});
  const authenticator = createAuthenticator(config, options.verifyAuth ?? null);
  const rateLimiter = new RateLimiter(config);
  const metrics = createMetrics();
  const push = createPushGateway({ config, env: options.env ?? process.env, authenticator, rateLimiter, metrics, origins: options.pushOrigins, fetchImpl: options.fetch ?? fetch, now: options.now });
  const rooms = new RoomRegistry(config, rateLimiter, options.now);

  const startedAt = Date.now();
  const connections = new Set();
  let nextPeerSeq = 0;
  let softRejects = 0;
  const ipOptions = { official: config.official, proxyHops: config.proxyHops, trustedProxies: config.trustedProxies };

  function getStats() {
    return {
      ...(config.official ? { mode: 'official' } : {}),
      ok: true,
      service: 'fuyu-mobile-relay',
      version: SERVICE_VERSION,
      protocolVersion: PROTOCOL_VERSION,
      uptimeSec: Math.floor((Date.now() - startedAt) / 1000),
      rooms: rooms.size,
      connections: connections.size,
      authMode: authenticator.mode,
      pushEnabled: push.enabled,
      push: push.status(),
    };
  }

  function sendErrorAndClose(ws, code, closeCode, message) {
    ws.sendText(JSON.stringify({ type: 'error', code, message }));
    ws.close(closeCode, code);
  }

  function refuseUpgrade(req, socket, head, reason, status, code, closeCode, message) {
    metrics.reject(reason);
    if (config.official && softRejects < MAX_SOFT_REJECTS) {
      const ws = upgradeWebSocket(req, socket, head, { maxFrameBytes: 1024 });
      if (ws) {
        softRejects += 1;
        ws.on('close', () => {
          softRejects -= 1;
        });
        sendErrorAndClose(ws, code, closeCode, message);
      }
      return;
    }
    rejectUpgrade(socket, status, 'Too Many Requests', message);
  }

  function releaseDevice(peer) {
    if (peer.deviceSlot) {
      rateLimiter.releaseDevice(peer.deviceSlot);
      peer.deviceSlot = null;
    }
  }

  function gauges() {
    const mem = process.memoryUsage();
    return {
      rooms: rooms.size,
      connections: connections.size,
      maxConnections: config.maxConnections,
      maxRooms: config.maxRooms,
      uptimeSec: Math.floor((Date.now() - startedAt) / 1000),
      rssBytes: mem.rss,
      heapUsedBytes: mem.heapUsed,
      cpuSeconds: Math.round(((process.cpuUsage().user + process.cpuUsage().system) / 1e6) * 100) / 100,
    };
  }

  async function handleJoin(peer, msg) {
    const validated = validateJoinMessage(msg);
    if (!validated.ok) {
      sendErrorAndClose(peer.ws, validated.code, CLOSE_CODE.BAD_MESSAGE, validated.message);
      return;
    }

    const join = validated.value;
    const deviceKey = `${join.roomId}\0${join.deviceId}`;
    if (!rateLimiter.acquireDevice(deviceKey)) {
      metrics.reject('device_limit');
      sendErrorAndClose(peer.ws, 'DEVICE_LIMIT', CLOSE_CODE.CAPACITY_EXCEEDED, 'too many connections for this device');
      return;
    }
    peer.deviceSlot = deviceKey;
    peer.joining = true;
    const authResult = await authenticator.verify({ role: join.role, scope: 'ws', accessCode: join.accessCode, authToken: join.authToken });

    if (peer.closed || peer.ws.readyState !== 'OPEN') {
      releaseDevice(peer);
      return;
    }
    if (!authResult.allowed) {
      releaseDevice(peer);
      metrics.reject('auth');
      sendErrorAndClose(peer.ws, 'AUTH_FAILED', authResult.closeCode, authResult.reason);
      return;
    }

    const joined = rooms.join(peer, join, authResult);
    if (!joined.ok) {
      releaseDevice(peer);
      metrics.reject(joined.code === 'ROOM_FULL' ? 'room_full' : joined.code === 'ROOM_CAPACITY' ? 'room_capacity' : 'bad_join');
      sendErrorAndClose(peer.ws, joined.code, joined.closeCode, joined.message);
      return;
    }

    if (peer.helloTimer) {
      clearTimeout(peer.helloTimer);
      peer.helloTimer = null;
    }

    peer.ws.sendText(JSON.stringify({
      type: 'joined',
      protocolVersion: PROTOCOL_VERSION,
      deviceId: join.deviceId,
      role: join.role,
      tier: peer.tier,
      peers: joined.existingPeers,
      limits: {
        maxFrameBytes: config.maxFrameBytes,
        maxFramesPerWindow: peer.limits.maxFramesPerWindow ?? config.maxFramesPerWindow,
        maxBytesPerWindow: peer.limits.maxBytesPerWindow ?? config.maxBytesPerWindow,
      },
    }));
  }

  const server = createServer((req, res) => {
    const parsedUrl = parseRequestUrl(req.url);
    if (!parsedUrl) {
      rejectBadTarget(res);
      return;
    }
    if (req.method === 'GET' && parsedUrl.pathname === '/healthz') {
      sendJson(res, 200, getStats());
      return;
    }
    if (req.method === 'POST' && push.handles(parsedUrl.pathname)) {
      void push.handle(req, res, parsedUrl.pathname);
      return;
    }
    sendJson(res, 404, { ok: false, code: 'NOT_FOUND' });
  });

  server.on('connection', guardSocket);
  server.on('clientError', (_err, socket) => {
    guardSocket(socket);
    if (!socket.destroyed) socket.destroy();
  });

  server.on('upgrade', (req, socket, head) => {
    guardSocket(socket);
    const parsedUrl = parseRequestUrl(req.url);
    if (!parsedUrl) {
      rejectUpgrade(socket, 400, 'Bad Request', 'invalid request target');
      return;
    }
    if (parsedUrl.pathname !== config.wsPath) {
      rejectUpgrade(socket, 404, 'Not Found', 'unknown websocket path');
      return;
    }
    for (const forbidden of FORBIDDEN_QUERY_PARAMS) {
      if (parsedUrl.searchParams.has(forbidden)) {
        rejectUpgrade(socket, 400, 'Bad Request', 'credentials and roomId must not appear in query string');
        return;
      }
    }

    const ip = resolveClientIp(req, config.trustProxy, ipOptions);
    if (config.maxConnections > 0 && connections.size >= config.maxConnections) {
      refuseUpgrade(req, socket, head, 'busy', 503, 'RELAY_BUSY', CLOSE_CODE.CAPACITY_EXCEEDED, 'relay is full, try again later');
      return;
    }
    if (!rateLimiter.allowUpgrade(ip)) {
      refuseUpgrade(req, socket, head, 'ip_upgrades', 429, 'RATE_LIMITED', CLOSE_CODE.RATE_LIMITED, 'upgrade rate limit exceeded');
      return;
    }
    if (!rateLimiter.acquireConnection(ip)) {
      refuseUpgrade(req, socket, head, 'ip_connections', 429, 'IP_LIMIT', CLOSE_CODE.CAPACITY_EXCEEDED, 'ip connection limit reached');
      return;
    }

    const ws = upgradeWebSocket(req, socket, head, { maxFrameBytes: config.maxFrameBytes });
    if (!ws) {
      rateLimiter.releaseConnection(ip);
      return;
    }

    nextPeerSeq += 1;
    const peer = {
      ws,
      ip,
      peerKey: `p:${nextPeerSeq}`,
      roomId: null,
      deviceId: null,
      role: null,
      tier: 'self-hosted',
      limits: {},
      joined: false,
      joining: false,
      alive: true,
      closed: false,
      replaced: false,
      helloTimer: null,
    };

    connections.add(peer);
    peer.helloTimer = setTimeout(() => {
      if (!peer.joined && !peer.closed) {
        sendErrorAndClose(ws, 'HELLO_TIMEOUT', CLOSE_CODE.HELLO_TIMEOUT, 'join handshake timed out');
      }
    }, config.helloTimeoutMs);
    peer.helloTimer.unref();

    ws.on('pong', () => {
      peer.alive = true;
    });

    ws.on('message', ({ opcode, data, byteLength }) => {
      peer.alive = true;

      if (!peer.joined) {
        if (peer.joining) {
          sendErrorAndClose(ws, 'JOIN_IN_PROGRESS', CLOSE_CODE.BAD_MESSAGE, 'wait for joined acknowledgement');
          return;
        }
        if (opcode !== OPCODE.TEXT) {
          sendErrorAndClose(ws, 'JOIN_REQUIRED', CLOSE_CODE.BAD_MESSAGE, 'first frame must be json join');
          return;
        }
        const parsed = parseJsonMessage(data);
        if (!parsed.ok) {
          sendErrorAndClose(ws, parsed.code, CLOSE_CODE.BAD_MESSAGE, parsed.message);
          return;
        }
        void handleJoin(peer, parsed.value);
        return;
      }

      const rate = rateLimiter.consumeFrame(peer.peerKey, peer.roomId, byteLength, peer.limits, `${peer.roomId}|${peer.deviceId}`);
      if (!rate.allowed) {
        metrics.reject(rate.metric);
        sendErrorAndClose(ws, 'RATE_LIMITED', CLOSE_CODE.RATE_LIMITED, rate.reason);
        return;
      }

      if (opcode === OPCODE.BINARY) {
        rooms.forwardBinary(peer, data);
        return;
      }

      const parsed = parseJsonMessage(data);
      if (!parsed.ok) {
        sendErrorAndClose(ws, parsed.code, CLOSE_CODE.BAD_MESSAGE, parsed.message);
        return;
      }

      const msg = parsed.value;
      if (msg.type === 'ping') {
        ws.sendText(JSON.stringify({ type: 'pong', ts: typeof msg.ts === 'number' ? msg.ts : Date.now() }));
        return;
      }
      if (msg.type === 'pong') {
        return;
      }
      if (msg.type === 'cipher') {
        const validated = validateCipherEnvelope(msg, config.maxFrameBytes);
        if (!validated.ok) {
          sendErrorAndClose(ws, validated.code, CLOSE_CODE.BAD_MESSAGE, validated.message);
          return;
        }
        rooms.forwardCipher(peer, validated.value);
        return;
      }
      sendErrorAndClose(ws, 'UNSUPPORTED_TYPE', CLOSE_CODE.BAD_MESSAGE, 'only opaque cipher frames are relayed');
    });

    ws.on('close', () => {
      if (peer.closed) {
        return;
      }
      peer.closed = true;
      if (peer.helloTimer) {
        clearTimeout(peer.helloTimer);
        peer.helloTimer = null;
      }
      connections.delete(peer);
      rateLimiter.releaseConnection(ip);
      releaseDevice(peer);
      if (!peer.replaced) {
        rooms.remove(peer);
      } else {
        rateLimiter.clearPeer(peer.peerKey);
      }
    });
  });

  const heartbeatTimer = setInterval(() => {
    for (const peer of connections) {
      if (!peer.alive) {
        peer.ws.terminate();
        continue;
      }
      peer.alive = false;
      peer.ws.ping();
    }
  }, config.heartbeatIntervalMs);
  heartbeatTimer.unref();

  const reapTimer =
    config.roomIdleMs > 0
      ? setInterval(() => {
          for (const peer of rooms.idlePeers(config.roomIdleMs)) {
            metrics.reject('idle');
            sendErrorAndClose(peer.ws, 'ROOM_IDLE', CLOSE_CODE.IDLE, 'room idle, reconnect when needed');
          }
        }, Math.min(60_000, config.roomIdleMs))
      : null;
  reapTimer?.unref();

  const metricsServer = createMetricsServer(
    () => ({ ...gauges(), ...metrics.snapshot() }),
    () => renderPrometheus(metrics, gauges()),
  );

  function listenMetrics(port = config.metricsPort, host = config.metricsHost) {
    return new Promise((resolve, reject) => {
      metricsServer.once('error', reject);
      metricsServer.listen(port, host, () => {
        metricsServer.off('error', reject);
        resolve(metricsServer.address());
      });
    });
  }

  function listen(port = config.port, host = config.host) {
    return new Promise((resolve, reject) => {
      server.once('error', reject);
      server.listen(port, host, () => {
        server.off('error', reject);
        resolve(server.address());
      });
    });
  }

  function close() {
    clearInterval(heartbeatTimer);
    if (reapTimer) {
      clearInterval(reapTimer);
    }
    metricsServer.close();
    metricsServer.closeAllConnections?.();
    rateLimiter.destroy();
    push.close();
    for (const peer of connections) {
      if (peer.helloTimer) {
        clearTimeout(peer.helloTimer);
      }
      peer.ws.close(CLOSE_CODE.GOING_AWAY, 'relay shutting down');
      peer.ws.terminate();
    }
    connections.clear();
    rooms.clear();
    server.closeAllConnections?.();
    return new Promise((resolve) => {
      server.close(() => resolve());
    });
  }

  return Object.freeze({ server, config, listen, listenMetrics, close, getStats, metrics, renderMetrics: () => renderPrometheus(metrics, gauges()) });
}
