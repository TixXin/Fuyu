export function createWebhookSender({ url, secret = '', timeoutMs = 4000, fetchImpl = fetch }) {
  async function send(message, alertText) {
    const headers = { 'content-type': 'application/json' };
    if (secret) {
      headers.authorization = `Bearer ${secret}`;
    }
    const isLive = message.kind === 'la-update' || message.kind === 'la-end' || message.kind === 'live';
    const alert = isLive ? (message.live?.alert ? alertText : null) : message.kind === 'update' ? null : alertText;
    try {
      const response = await fetchImpl(url, {
        method: 'POST',
        headers,
        body: JSON.stringify({
          platform: message.platform,
          token: message.token,
          environment: message.environment,
          kind: message.kind,
          envelope: message.envelope,
          collapseId: message.collapseId ?? null,
          ttlSeconds: message.ttlSeconds,
          alert,
          ...(message.live ? { live: message.live } : {}),
        }),
        signal: AbortSignal.timeout(timeoutMs),
      });
      if (response.ok) {
        return { ok: true };
      }
      if (response.status === 410) {
        return { ok: false, gone: true };
      }
      return { ok: false, retryable: response.status === 429 || response.status >= 500, status: response.status };
    } catch {
      return { ok: false, retryable: true, status: 0 };
    }
  }

  return Object.freeze({ send, close() {} });
}
