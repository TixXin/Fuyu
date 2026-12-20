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

const SELF_HOSTED = Object.freeze({
  maxConnections: 0,
  maxConnectionsPerDevice: 0,
  maxRooms: 1000,
  maxPeersPerRoom: 8,
  maxConnectionsPerIp: 32,
  maxUpgradesPerWindow: 60,
  roomIdleMs: 0,
  maxFramesPerWindow: 600,
  maxBytesPerWindow: 4_194_304,
  proxyHops: 0,
  metricsPort: 0,
  maxWakeRequestsPerWindow: 30,
  maxPushGrantsPerWindow: 30,
  maxPushPerDevicePerWindow: 30,
  maxPushPerRoomPerWindow: 120,
  maxPushPerDevicePerDay: 0,
  maxLivePerDevicePerHour: 120,
});

export const OFFICIAL_DEFAULTS = Object.freeze({
  maxConnections: 5000,
  maxConnectionsPerDevice: 8,
  maxRooms: 3000,
  maxPeersPerRoom: 4,
  maxConnectionsPerIp: 48,
  maxUpgradesPerWindow: 90,
  roomIdleMs: 3_600_000,
  maxFramesPerWindow: 900,
  maxBytesPerWindow: 8_388_608,
  proxyHops: 1,
  metricsPort: 9464,
  maxWakeRequestsPerWindow: 60,
  maxPushGrantsPerWindow: 20,
  maxPushPerDevicePerWindow: 20,
  maxPushPerRoomPerWindow: 40,
  maxPushPerDevicePerDay: 300,
  maxLivePerDevicePerHour: 60,
});

function parseList(raw) {
  return String(raw ?? '')
    .split(',')
    .map((item) => item.trim())
    .filter(Boolean);
}

export function loadConfig(env = process.env, overrides = {}) {
  const official = String(env.FUYU_RELAY_MODE ?? '').trim().toLowerCase() === 'official';
  const d = official ? OFFICIAL_DEFAULTS : SELF_HOSTED;
  const base = {
    official,
    host: String(env.FUYU_RELAY_HOST ?? '0.0.0.0').trim() || '0.0.0.0',
    port: parsePositiveInt(env.FUYU_RELAY_PORT, 8787, 0, 65535),
    trustProxy: parseBoolean(env.FUYU_RELAY_TRUST_PROXY, false),
    proxyHops: parsePositiveInt(env.FUYU_RELAY_PROXY_HOPS, d.proxyHops, 0, 8),
    trustedProxies: parseList(env.FUYU_RELAY_TRUSTED_PROXIES),
    wsPath: String(env.FUYU_RELAY_WS_PATH ?? '/ws').trim() || '/ws',
    accessCode: String(env.FUYU_RELAY_ACCESS_CODE ?? '').trim(),
    authWebhookUrl: parseOptionalUrl(env.FUYU_RELAY_AUTH_WEBHOOK ?? ''),
    authWebhookSecret: String(env.FUYU_RELAY_AUTH_SECRET ?? '').trim(),
    authTimeoutMs: parsePositiveInt(env.FUYU_RELAY_AUTH_TIMEOUT_MS, 4000, 200, 30000),
    pushWebhookUrl: parseOptionalUrl(env.FUYU_RELAY_PUSH_WEBHOOK ?? ''),
    pushWebhookSecret: String(env.FUYU_RELAY_PUSH_SECRET ?? '').trim(),
    pushTimeoutMs: parsePositiveInt(env.FUYU_RELAY_PUSH_TIMEOUT_MS, 4000, 200, 30000),
    maxConnections: parsePositiveInt(env.FUYU_RELAY_MAX_CONNECTIONS, d.maxConnections, 0, 1_000_000),
    maxConnectionsPerDevice: parsePositiveInt(env.FUYU_RELAY_MAX_CONNECTIONS_PER_DEVICE, d.maxConnectionsPerDevice, 0, 1000),
    maxRooms: parsePositiveInt(env.FUYU_RELAY_MAX_ROOMS, d.maxRooms, 1, 1_000_000),
    maxPeersPerRoom: parsePositiveInt(env.FUYU_RELAY_MAX_PEERS_PER_ROOM, d.maxPeersPerRoom, 2, 64),
    maxConnectionsPerIp: parsePositiveInt(env.FUYU_RELAY_MAX_CONNECTIONS_PER_IP, d.maxConnectionsPerIp, 1, 100_000),
    roomIdleMs: parsePositiveInt(env.FUYU_RELAY_ROOM_IDLE_MS, d.roomIdleMs, 0, 86_400_000),
    maxFrameBytes: parsePositiveInt(env.FUYU_RELAY_MAX_FRAME_BYTES, 262_144, 1024, 4_194_304),
    helloTimeoutMs: parsePositiveInt(env.FUYU_RELAY_HELLO_TIMEOUT_MS, 10_000, 500, 60_000),
    heartbeatIntervalMs: parsePositiveInt(env.FUYU_RELAY_HEARTBEAT_INTERVAL_MS, 25_000, 500, 120_000),
    heartbeatTimeoutMs: parsePositiveInt(env.FUYU_RELAY_HEARTBEAT_TIMEOUT_MS, 15_000, 500, 120_000),
    rateLimitWindowMs: parsePositiveInt(env.FUYU_RELAY_RATE_WINDOW_MS, 60_000, 1000, 3_600_000),
    maxUpgradesPerWindow: parsePositiveInt(env.FUYU_RELAY_MAX_UPGRADES_PER_WINDOW, d.maxUpgradesPerWindow, 1, 1_000_000),
    maxFramesPerWindow: parsePositiveInt(env.FUYU_RELAY_MAX_FRAMES_PER_WINDOW, d.maxFramesPerWindow, 1, 1_000_000),
    maxBytesPerWindow: parsePositiveInt(env.FUYU_RELAY_MAX_BYTES_PER_WINDOW, d.maxBytesPerWindow, 1024, 1_073_741_824),
    maxWakeRequestsPerWindow: parsePositiveInt(env.FUYU_RELAY_MAX_WAKE_PER_WINDOW, d.maxWakeRequestsPerWindow, 1, 1_000_000),
    metricsHost: String(env.FUYU_RELAY_METRICS_HOST ?? '127.0.0.1').trim() || '127.0.0.1',
    metricsPort: parsePositiveInt(env.FUYU_RELAY_METRICS_PORT, d.metricsPort, 0, 65535),
    pushEnabled: parseBoolean(env.FUYU_PUSH_ENABLED, false),
    pushGrantTtlDays: parsePositiveInt(env.FUYU_PUSH_GRANT_TTL_DAYS, 30, 1, 365),
    pushRevokedFile: String(env.FUYU_PUSH_REVOKED_FILE ?? '').trim(),
    maxPushGrantsPerWindow: parsePositiveInt(env.FUYU_PUSH_MAX_GRANTS_PER_WINDOW, d.maxPushGrantsPerWindow, 1, 1_000_000),
    maxPushPerDevicePerWindow: parsePositiveInt(env.FUYU_PUSH_MAX_PER_DEVICE, d.maxPushPerDevicePerWindow, 1, 1_000_000),
    maxPushPerRoomPerWindow: parsePositiveInt(env.FUYU_PUSH_MAX_PER_ROOM, d.maxPushPerRoomPerWindow, 1, 1_000_000),
    maxPushPerDevicePerDay: parsePositiveInt(env.FUYU_PUSH_MAX_PER_DEVICE_PER_DAY, d.maxPushPerDevicePerDay, 0, 1_000_000),
    maxLivePerDevicePerHour: parsePositiveInt(env.FUYU_PUSH_MAX_LIVE_PER_DEVICE_PER_HOUR, d.maxLivePerDevicePerHour, 0, 1_000_000),
  };

  return Object.freeze({
    ...base,
    ...overrides,
  });
}
