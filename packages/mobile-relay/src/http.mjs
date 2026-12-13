export const MAX_HTTP_BODY_BYTES = 8192;

export function resolveClientIp(req, trustProxy) {
  if (trustProxy) {
    const forwarded = req.headers['x-forwarded-for'];
    if (typeof forwarded === 'string' && forwarded.trim().length > 0) {
      return forwarded.split(',')[0].trim();
    }
  }
  return req.socket?.remoteAddress ?? 'unknown';
}

export function sendJson(res, statusCode, body) {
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
