import { BlockList, isIP } from 'node:net';

export const MAX_HTTP_BODY_BYTES = 8192;

const trustedCache = new WeakMap();

function trustedList(entries) {
  let list = trustedCache.get(entries);
  if (!list) {
    list = new BlockList();
    for (const entry of entries) {
      const [address, prefix] = entry.split('/');
      const family = isIP(address);
      if (!family) {
        continue;
      }
      const type = family === 6 ? 'ipv6' : 'ipv4';
      if (prefix === undefined) {
        list.addAddress(address, type);
      } else {
        list.addSubnet(address, Number(prefix), type);
      }
    }
    trustedCache.set(entries, list);
  }
  return list;
}

export function canonicalIp(raw) {
  const text = String(raw ?? '').trim().replace(/^\[|\]$/g, '');
  const mapped = text.match(/^::ffff:(\d+\.\d+\.\d+\.\d+)$/i);
  const value = mapped ? mapped[1] : text;
  const family = isIP(value);
  if (family === 4) {
    return value;
  }
  if (family === 6) {
    const [head, tail = ''] = value.toLowerCase().split('%')[0].split('::');
    const front = head ? head.split(':') : [];
    const back = value.includes('::') && tail ? tail.split(':') : [];
    const groups = value.includes('::') ? [...front, ...Array(Math.max(0, 8 - front.length - back.length)).fill('0'), ...back] : front;
    return `${groups.slice(0, 4).map((group) => Number.parseInt(group || '0', 16).toString(16)).join(':')}::/64`;
  }
  return '';
}

export function resolveClientIp(req, trustProxy, options = {}) {
  const remote = req.socket?.remoteAddress ?? 'unknown';
  const official = Boolean(options.official);
  const fallback = official ? canonicalIp(remote) || remote : remote;
  if (!trustProxy) {
    return fallback;
  }
  const trusted = options.trustedProxies ?? [];
  if (trusted.length > 0) {
    const raw = String(remote).replace(/^::ffff:/i, '');
    const family = isIP(raw);
    if (family === 0 || !trustedList(trusted).check(raw, family === 6 ? 'ipv6' : 'ipv4')) {
      return fallback;
    }
  }
  const forwarded = req.headers['x-forwarded-for'];
  if (typeof forwarded !== 'string' || forwarded.trim().length === 0) {
    return fallback;
  }
  const parts = forwarded.split(',').map((part) => part.trim()).filter(Boolean);
  const hops = options.proxyHops ?? 0;
  if (hops === 0) {
    return parts[0] ?? fallback;
  }
  const candidate = parts[parts.length - hops];
  const canonical = candidate === undefined ? '' : canonicalIp(candidate);
  return canonical || fallback;
}

export function parseRequestUrl(target) {
  try {
    return new URL(target, 'http://request.local');
  } catch {
    return null;
  }
}

export function rejectBadTarget(res) {
  if (res.destroyed || res.writableEnded) return;
  res.setHeader('connection', 'close');
  sendJson(res, 400, { ok: false, code: 'BAD_REQUEST_TARGET' });
}

export function sendJson(res, statusCode, body) {
  if (res.destroyed || res.writableEnded) {
    return;
  }
  const payload = JSON.stringify(body);
  if (statusCode === 413) {
    res.setHeader('connection', 'close');
  }
  res.writeHead(statusCode, {
    'content-type': 'application/json; charset=utf-8',
    'content-length': Buffer.byteLength(payload),
    'cache-control': 'no-store',
    'x-content-type-options': 'nosniff',
  });
  res.end(payload);
}

export function readJsonBody(req, maxBytes = MAX_HTTP_BODY_BYTES) {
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
        req.removeAllListeners('data');
        req.pause();
        finish({ ok: false, statusCode: 413, code: 'BODY_TOO_LARGE', message: 'request body too large' });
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

export function extractBearerToken(headerValue) {
  if (typeof headerValue !== 'string') {
    return '';
  }
  const match = headerValue.match(/^Bearer\s+(.+)$/i);
  return match ? match[1].trim() : '';
}
