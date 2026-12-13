function parsePositiveInt(raw, fallback, min = 1, max = Number.MAX_SAFE_INTEGER) {
  if (raw === undefined || raw === null || raw === '') {
    return fallback;
  }
  const num = Number.parseInt(String(raw), 10);
  if (!Number.isFinite(num) || num < min || num > max) {
    return fallback;
  }
  return num;
}

function parseBoolean(raw, fallback = false) {
  if (raw === undefined || raw === null || raw === '') {
    return fallback;
  }
  const normalized = String(raw).trim().toLowerCase();
  if (normalized === '1' || normalized === 'true' || normalized === 'yes') {
    return true;
  }
  if (normalized === '0' || normalized === 'false' || normalized === 'no') {
    return false;
  }
  return fallback;
}

function parseOptionalUrl(raw) {
  if (typeof raw !== 'string' || raw.trim() === '') {
    return '';
  }
  const trimmed = raw.trim();
  const parsed = new URL(trimmed);
  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
    throw new Error(`Unsupported webhook protocol: ${parsed.protocol}`);
  }
  return parsed.toString();
}

export function loadConfig(env = process.env, overrides = {}) {
  const base = {
    host: String(env.FUYU_RELAY_HOST ?? '0.0.0.0').trim() || '0.0.0.0',
    port: parsePositiveInt(env.FUYU_RELAY_PORT, 8787, 0, 65535),
    trustProxy: parseBoolean(env.FUYU_RELAY_TRUST_PROXY, false),
    wsPath: String(env.FUYU_RELAY_WS_PATH ?? '/ws').trim() || '/ws',
    accessCode: String(env.FUYU_RELAY_ACCESS_CODE ?? '').trim(),
    authWebhookUrl: parseOptionalUrl(env.FUYU_RELAY_AUTH_WEBHOOK ?? ''),
    authWebhookSecret: String(env.FUYU_RELAY_AUTH_SECRET ?? '').trim(),
    authTimeoutMs: parsePositiveInt(env.FUYU_RELAY_AUTH_TIMEOUT_MS, 4000, 200, 30000),
    pushWebhookUrl: parseOptionalUrl(env.FUYU_RELAY_PUSH_WEBHOOK ?? ''),
    pushWebhookSecret: String(env.FUYU_RELAY_PUSH_SECRET ?? '').trim(),
    pushTimeoutMs: parsePositiveInt(env.FUYU_RELAY_PUSH_TIMEOUT_MS, 4000, 200, 30000),
    maxRooms: parsePositiveInt(env.FUYU_RELAY_MAX_ROOMS, 1000, 1, 100000),
    maxPeersPerRoom: parsePositiveInt(env.FUYU_RELAY_MAX_PEERS_PER_ROOM, 8, 2, 64),
    maxConnectionsPerIp: parsePositiveInt(env.FUYU_RELAY_MAX_CONNECTIONS_PER_IP, 32, 1, 10000),
    maxFrameBytes: parsePositiveInt(env.FUYU_RELAY_MAX_FRAME_BYTES, 262_144, 1024, 4_194_304),
    helloTimeoutMs: parsePositiveInt(env.FUYU_RELAY_HELLO_TIMEOUT_MS, 10_000, 500, 60_000),
    heartbeatIntervalMs: parsePositiveInt(env.FUYU_RELAY_HEARTBEAT_INTERVAL_MS, 25_000, 500, 120_000),
    heartbeatTimeoutMs: parsePositiveInt(env.FUYU_RELAY_HEARTBEAT_TIMEOUT_MS, 15_000, 500, 120_000),
    rateLimitWindowMs: parsePositiveInt(env.FUYU_RELAY_RATE_WINDOW_MS, 60_000, 1000, 3_600_000),
    maxUpgradesPerWindow: parsePositiveInt(env.FUYU_RELAY_MAX_UPGRADES_PER_WINDOW, 60, 1, 100_000),
    maxFramesPerWindow: parsePositiveInt(env.FUYU_RELAY_MAX_FRAMES_PER_WINDOW, 600, 1, 1_000_000),
    maxBytesPerWindow: parsePositiveInt(env.FUYU_RELAY_MAX_BYTES_PER_WINDOW, 4_194_304, 1024, 1_073_741_824),
    maxWakeRequestsPerWindow: parsePositiveInt(env.FUYU_RELAY_MAX_WAKE_PER_WINDOW, 30, 1, 100_000),
    pushEnabled: parseBoolean(env.FUYU_PUSH_ENABLED, false),
    pushGrantTtlDays: parsePositiveInt(env.FUYU_PUSH_GRANT_TTL_DAYS, 30, 1, 365),
    maxPushGrantsPerWindow: parsePositiveInt(env.FUYU_PUSH_MAX_GRANTS_PER_WINDOW, 30, 1, 100_000),
    maxPushPerDevicePerWindow: parsePositiveInt(env.FUYU_PUSH_MAX_PER_DEVICE, 30, 1, 100_000),
    maxPushPerRoomPerWindow: parsePositiveInt(env.FUYU_PUSH_MAX_PER_ROOM, 120, 1, 1_000_000),
  };

  return Object.freeze({
    ...base,
    ...overrides,
  });
}
