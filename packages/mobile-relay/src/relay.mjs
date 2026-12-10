import { createServer } from 'node:http';
import { createAuthenticator } from './auth.mjs';
import { loadConfig } from './config.mjs';
import {
  CLOSE_CODE,
  PROTOCOL_VERSION,
  parseJsonMessage,
  validateCipherEnvelope,
  validateJoinMessage,
} from './protocol.mjs';
import { createPushDispatcher, validateWakePayload } from './pushHook.mjs';
import { RateLimiter } from './rateLimit.mjs';
import { RoomRegistry } from './rooms.mjs';
import { OPCODE, rejectUpgrade, upgradeWebSocket } from './ws.mjs';

const SERVICE_VERSION = '0.1.0';
const MAX_HTTP_BODY_BYTES = 8192;
const FORBIDDEN_QUERY_PARAMS = ['roomId', 'room', 'token', 'authToken', 'accessCode', 'secret'];

function resolveClientIp(req, trustProxy) {
  if (trustProxy) {
    const forwarded = req.headers['x-forwarded-for'];
    if (typeof forwarded === 'string' && forwarded.trim().length > 0) {
      return forwarded.split(',')[0].trim();
    }
  }
  return req.socket?.remoteAddress ?? 'unknown';
}

function sendJson(res, statusCode, body) {
  const payload = JSON.stringify(body);
  res.writeHead(statusCode, {
    'content-type': 'application/json; charset=utf-8',
    'content-length': Buffer.byteLength(payload),
    'cache-control': 'no-store',
    'x-content-type-options': 'nosniff',
  });
  res.end(payload);
}

function readJsonBody(req, maxBytes = MAX_HTTP_BODY_BYTES) {
  return new Promise((resolve) => {
    const chunks = [];
    let total = 0;
    let settled = false;
    const finish = (result) => {
      if (!settled) {
        settled = true;
        resolve(result);
      }
    };
    req.on('data', (chunk) => {
      total += chunk.length;
      if (total > maxBytes) {
        finish({ ok: false, statusCode: 413, code: 'BODY_TOO_LARGE', message: 'request body too large' });
        req.destroy();
        return;
      }
      chunks.push(chunk);
    });
    req.on('end', () => {
      try {
        finish({ ok: true, value: JSON.parse(Buffer.concat(chunks, total).toString('utf8')) });
      } catch {
        finish({ ok: false, statusCode: 400, code: 'INVALID_JSON', message: 'invalid json body' });
      }
    });
    req.on('error', () => {
      finish({ ok: false, statusCode: 400, code: 'READ_ERROR', message: 'failed to read body' });
    });
  });
}

function extractBearerToken(headerValue) {
  if (typeof headerValue !== 'string') {
    return '';
  }
  const match = headerValue.match(/^Bearer\s+(.+)$/i);
  return match ? match[1].trim() : '';
}

export function createRelayServer(options = {}) {
  const config = loadConfig(options.env ?? process.env, options.config ?? {});
  const authenticator = createAuthenticator(config, options.verifyAuth ?? null);
  const pushDispatcher = createPushDispatcher(config, options.sendPush ?? null);
  const rateLimiter = new RateLimiter(config);
  const rooms = new RoomRegistry(config, rateLimiter);

  const startedAt = Date.now();
  const connections = new Set();
  let nextPeerSeq = 0;

  function getStats() {
    return {
      ok: true,
      service: 'fuyu-mobile-relay',
      version: SERVICE_VERSION,
      protocolVersion: PROTOCOL_VERSION,
      uptimeSec: Math.floor((Date.now() - startedAt) / 1000),
      rooms: rooms.size,
      connections: connections.size,
      authMode: authenticator.mode,
      pushEnabled: pushDispatcher.enabled,
    };
  }

  function sendErrorAndClose(ws, code, closeCode, message) {
    ws.sendText(JSON.stringify({ type: 'error', code, message }));
    ws.close(closeCode, code);
  }

  async function handleJoin(peer, msg) {
    const validated = validateJoinMessage(msg);
    if (!validated.ok) {
      sendErrorAndClose(peer.ws, validated.code, CLOSE_CODE.BAD_MESSAGE, validated.message);
      return;
    }

    const join = validated.value;
    peer.joining = true;
    const authResult = await authenticator.verify({
      role: join.role,
      scope: 'ws',
      accessCode: join.accessCode,
      authToken: join.authToken,
    });

    if (peer.closed || peer.ws.readyState !== 'OPEN') {
      return;
    }
    if (!authResult.allowed) {
      sendErrorAndClose(peer.ws, 'AUTH_FAILED', authResult.closeCode, authResult.reason);
      return;
    }

    const joined = rooms.join(peer, join, authResult);
    if (!joined.ok) {
      sendErrorAndClose(peer.ws, joined.code, joined.closeCode, joined.message);
      return;
    }

    if (peer.helloTimer) {
      clearTimeout(peer.helloTimer);
      peer.helloTimer = null;
    }

    peer.ws.sendText(
      JSON.stringify({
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
      }),
    );
  }

  async function handleWakeRequest(req, res) {
    if (!pushDispatcher.enabled) {
      sendJson(res, 404, { ok: false, code: 'PUSH_DISABLED' });
      return;
    }
    const ip = resolveClientIp(req, config.trustProxy);
    if (!rateLimiter.allowWake(ip)) {
      sendJson(res, 429, { ok: false, code: 'RATE_LIMITED' });
      return;
    }

    const accessCode = typeof req.headers['x-fuyu-access-code'] === 'string' ? req.headers['x-fuyu-access-code'] : '';
    const authResult = await authenticator.verify({
      role: 'desktop',
      scope: 'wake',
      accessCode,
      authToken: extractBearerToken(req.headers.authorization),
    });
    if (!authResult.allowed) {
      sendJson(res, authResult.statusCode, { ok: false, code: 'AUTH_FAILED', message: authResult.reason });
      return;
    }

    const bodyResult = await readJsonBody(req);
    if (!bodyResult.ok) {
      sendJson(res, bodyResult.statusCode, { ok: false, code: bodyResult.code, message: bodyResult.message });
      return;
    }

    const validated = validateWakePayload(bodyResult.value);
    if (!validated.ok) {
      sendJson(res, 400, { ok: false, code: validated.code, message: validated.message });
      return;
    }

    const pushResult = await pushDispatcher.dispatch(validated.value, { tier: authResult.tier });
    if (!pushResult.ok) {
      sendJson(res, pushResult.statusCode, { ok: false, code: pushResult.code, message: pushResult.message });
      return;
    }
    sendJson(res, 202, { ok: true });
  }

  const server = createServer((req, res) => {
    const parsedUrl = new URL(req.url ?? '/', 'http://relay.local');
    if (req.method === 'GET' && parsedUrl.pathname === '/healthz') {
      sendJson(res, 200, getStats());
      return;
    }
    if (req.method === 'POST' && parsedUrl.pathname === '/v1/wake') {
      void handleWakeRequest(req, res);
      return;
    }
    sendJson(res, 404, { ok: false, code: 'NOT_FOUND' });
  });

  server.on('upgrade', (req, socket, head) => {
    const parsedUrl = new URL(req.url ?? '/', 'http://relay.local');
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

    const ip = resolveClientIp(req, config.trustProxy);
    if (!rateLimiter.allowUpgrade(ip)) {
      rejectUpgrade(socket, 429, 'Too Many Requests', 'upgrade rate limit exceeded');
      return;
    }
    if (!rateLimiter.acquireConnection(ip)) {
      rejectUpgrade(socket, 429, 'Too Many Requests', 'ip connection limit reached');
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

      const rate = rateLimiter.consumeFrame(peer.peerKey, peer.roomId, byteLength, peer.limits);
      if (!rate.allowed) {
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
    rateLimiter.destroy();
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

  return Object.freeze({ server, config, listen, close, getStats });
}
