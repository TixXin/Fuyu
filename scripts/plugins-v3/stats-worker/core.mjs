const DEFAULT_INDEX_URL = "https://raw.githubusercontent.com/TixXin/fuyu-plugins/main/index.v3.json";
const DEFAULT_ALLOWED_HOSTS = [
  "github.com",
  "objects.githubusercontent.com",
  "release-assets.githubusercontent.com",
];
const INDEX_CACHE_TTL_MS = 5 * 60_000;
const DAY_SECONDS = 86_400;
const HOUR_SECONDS = 3_600;
const MINUTE_SECONDS = 60;
const DEFAULT_RATE_LIMIT_PER_MINUTE = 30;
const DEFAULT_HOURLY_SPIKE_CAP = 500;
const PLUGIN_NAME_RE = /^@[a-z0-9][a-z0-9-]{0,38}\/[a-z0-9][a-z0-9._-]{0,127}$/;

function parsePositiveInt(raw, fallback) {
  const num = Number(raw);
  return Number.isSafeInteger(num) && num > 0 ? num : fallback;
}

function allowedHostsFrom(env) {
  const raw = typeof env.ALLOWED_REDIRECT_HOSTS === "string" ? env.ALLOWED_REDIRECT_HOSTS.trim() : "";
  if (!raw) return DEFAULT_ALLOWED_HOSTS;
  return raw.split(",").map((host) => host.trim().toLowerCase()).filter(Boolean);
}

export function isAllowedRedirectUrl(rawUrl, allowedHosts = DEFAULT_ALLOWED_HOSTS) {
  if (typeof rawUrl !== "string" || !rawUrl) return false;
  try {
    const parsed = new URL(rawUrl);
    if (parsed.protocol !== "https:") return false;
    return allowedHosts.includes(parsed.hostname.toLowerCase());
  } catch {
    return false;
  }
}

export function parseDownloadRoute(pathname) {
  const match = /^\/download\/(.+?)\/([^/]+)$/.exec(pathname);
  if (!match) return null;
  let pluginPart;
  let version;
  try {
    pluginPart = decodeURIComponent(match[1]);
    version = decodeURIComponent(match[2]);
  } catch {
    return null;
  }
  const normalized = pluginPart.startsWith("@") ? pluginPart : `@${pluginPart}`;
  if (!PLUGIN_NAME_RE.test(normalized)) return null;
  if (!version || version.includes("/") || version.includes("..")) return null;
  return { pluginName: normalized, version };
}

function isContinuationRange(request) {
  const range = request.headers.get("range");
  if (!range) return false;
  const match = /^bytes=(\d+)-/i.exec(range.trim());
  if (!match) return false;
  return Number(match[1]) > 0;
}

function clientAddress(request) {
  const cfIp = request.headers.get("cf-connecting-ip");
  if (cfIp && cfIp.trim()) return cfIp.trim();
  const forwarded = request.headers.get("x-forwarded-for");
  if (forwarded && forwarded.trim()) return forwarded.split(",")[0].trim();
  return "unknown";
}

async function sha256Hex(input) {
  const data = new TextEncoder().encode(input);
  const digest = await crypto.subtle.digest("SHA-256", data);
  return [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, "0")).join("");
}

function utcDayBucket(nowMs) {
  return new Date(nowMs).toISOString().slice(0, 10);
}

function utcHourBucket(nowMs) {
  return new Date(nowMs).toISOString().slice(0, 13);
}

function utcMinuteBucket(nowMs) {
  return new Date(nowMs).toISOString().slice(0, 16);
}

function jsonResponse(payload, status = 200, extraHeaders = {}) {
  return new Response(JSON.stringify(payload, null, 2), {
    status,
    headers: {
      "content-type": "application/json; charset=utf-8",
      ...extraHeaders,
    },
  });
}

function buildLookup(indexData) {
  const lookup = new Map();
  if (!indexData || !Array.isArray(indexData.plugins)) return lookup;
  for (const plugin of indexData.plugins) {
    if (!plugin || typeof plugin.name !== "string" || !Array.isArray(plugin.versions)) continue;
    const versions = new Map();
    for (const entry of plugin.versions) {
      if (entry && typeof entry.version === "string" && typeof entry.url === "string") {
        versions.set(entry.version, entry.url);
      }
    }
    lookup.set(plugin.name, versions);
  }
  return lookup;
}

async function readCounter(kv, key) {
  const raw = await kv.get(key);
  if (raw === null || raw === undefined) return 0;
  const num = Number(raw);
  return Number.isSafeInteger(num) && num >= 0 ? num : 0;
}

async function listAllCounts(kv) {
  const installs = {};
  let cursor;
  while (true) {
    const page = await kv.list({ prefix: "count:", cursor });
    const keys = Array.isArray(page?.keys) ? page.keys : [];
    for (const item of keys) {
      const name = item.name.slice("count:".length);
      if (!PLUGIN_NAME_RE.test(name)) continue;
      installs[name] = await readCounter(kv, item.name);
    }
    if (!page || page.list_complete || !page.cursor) break;
    cursor = page.cursor;
  }
  const sorted = {};
  for (const name of Object.keys(installs).sort()) {
    sorted[name] = installs[name];
  }
  return sorted;
}

export function createMemoryKv(now = () => Date.now()) {
  const store = new Map();
  const readLive = (key) => {
    const entry = store.get(key);
    if (!entry) return null;
    if (entry.expiresAt !== null && now() >= entry.expiresAt) {
      store.delete(key);
      return null;
    }
    return entry.value;
  };
  return {
    async get(key) {
      return readLive(key);
    },
    async put(key, value, options = {}) {
      const ttl = Number(options.expirationTtl);
      const expiresAt = Number.isFinite(ttl) && ttl > 0 ? now() + ttl * 1000 : null;
      store.set(key, { value: String(value), expiresAt });
    },
    async list(options = {}) {
      const prefix = options.prefix ?? "";
      const keys = [];
      for (const key of store.keys()) {
        if (key.startsWith(prefix) && readLive(key) !== null) {
          keys.push({ name: key });
        }
      }
      return { keys, list_complete: true, cursor: undefined };
    },
  };
}

export function createStatsHandler(options = {}) {
  const fetchImpl = options.fetch ?? globalThis.fetch;
  const now = options.now ?? (() => Date.now());
  let cachedIndex = null;

  async function loadLookup(env) {
    const indexUrl = typeof env.INDEX_URL === "string" && env.INDEX_URL.trim()
      ? env.INDEX_URL.trim()
      : DEFAULT_INDEX_URL;
    const current = now();
    if (cachedIndex && cachedIndex.url === indexUrl && current < cachedIndex.expiresAt) {
      return cachedIndex.lookup;
    }
    const response = await fetchImpl(indexUrl, { headers: { accept: "application/json" } });
    if (!response.ok) {
      throw new Error(`Failed to fetch plugin index (${response.status})`);
    }
    const indexData = await response.json();
    const lookup = buildLookup(indexData);
    cachedIndex = { url: indexUrl, lookup, expiresAt: current + INDEX_CACHE_TTL_MS };
    return lookup;
  }

  async function recordInstall(kv, env, request, pluginName) {
    if (!kv || request.method !== "GET" || isContinuationRange(request)) return false;
    const current = now();
    const salt = typeof env.HASH_SALT === "string" && env.HASH_SALT ? env.HASH_SALT : "fuyu-default-salt";
    const ip = clientAddress(request);
    const day = utcDayBucket(current);
    const minute = utcMinuteBucket(current);
    const hour = utcHourBucket(current);

    const dedupHash = await sha256Hex(`${salt}|${day}|${ip}|${pluginName}`);
    const dedupKey = `dedup:${day}:${dedupHash}`;
    if ((await kv.get(dedupKey)) !== null) return false;

    const rateLimit = parsePositiveInt(env.RATE_LIMIT_PER_MINUTE, DEFAULT_RATE_LIMIT_PER_MINUTE);
    const ipHash = await sha256Hex(`${salt}|${minute}|${ip}`);
    const rateKey = `rate:${minute}:${ipHash}`;
    const rateCount = await readCounter(kv, rateKey);
    if (rateCount >= rateLimit) return false;

    const spikeCap = parsePositiveInt(env.HOURLY_SPIKE_CAP, DEFAULT_HOURLY_SPIKE_CAP);
    const spikeKey = `spike:${hour}:${pluginName}`;
    const spikeCount = await readCounter(kv, spikeKey);
    if (spikeCount >= spikeCap) return false;

    const countKey = `count:${pluginName}`;
    const nextCount = (await readCounter(kv, countKey)) + 1;
    await Promise.all([
      kv.put(dedupKey, "1", { expirationTtl: DAY_SECONDS }),
      kv.put(rateKey, String(rateCount + 1), { expirationTtl: MINUTE_SECONDS * 2 }),
      kv.put(spikeKey, String(spikeCount + 1), { expirationTtl: HOUR_SECONDS * 2 }),
      kv.put(countKey, String(nextCount)),
    ]);
    return true;
  }

  return async function handleRequest(request, env = {}) {
    const url = new URL(request.url);
    if (url.pathname === "/health") {
      if (request.method !== "GET" && request.method !== "HEAD") {
        return jsonResponse({ error: "Method Not Allowed" }, 405);
      }
      return jsonResponse({ ok: true }, 200, { "cache-control": "no-store" });
    }

    if (url.pathname === "/stats.json") {
      if (request.method !== "GET" && request.method !== "HEAD") {
        return jsonResponse({ error: "Method Not Allowed" }, 405);
      }
      const requiredToken = typeof env.STATS_READ_TOKEN === "string" ? env.STATS_READ_TOKEN.trim() : "";
      if (requiredToken) {
        const auth = request.headers.get("authorization") ?? "";
        if (auth !== `Bearer ${requiredToken}`) {
          return jsonResponse({ error: "Unauthorized" }, 401, { "cache-control": "no-store" });
        }
      }
      const installs = env.STATS_KV ? await listAllCounts(env.STATS_KV) : {};
      return jsonResponse(
        {
          format: 1,
          generatedAt: new Date(now()).toISOString(),
          installs,
        },
        200,
        { "cache-control": requiredToken ? "no-store" : "public, max-age=300" },
      );
    }

    if (url.pathname.startsWith("/download/")) {
      if (request.method !== "GET" && request.method !== "HEAD") {
        return jsonResponse({ error: "Method Not Allowed" }, 405);
      }
      const route = parseDownloadRoute(url.pathname);
      if (!route) return jsonResponse({ error: "Invalid download route" }, 400);
      let lookup;
      try {
        lookup = await loadLookup(env);
      } catch {
        return jsonResponse({ error: "Plugin index unavailable" }, 502);
      }
      const targetUrl = lookup.get(route.pluginName)?.get(route.version);
      if (!targetUrl) return jsonResponse({ error: "Plugin version not found" }, 404);
      if (!isAllowedRedirectUrl(targetUrl, allowedHostsFrom(env))) {
        return jsonResponse({ error: "Target download host is not allowed" }, 502);
      }
      const counted = await recordInstall(env.STATS_KV, env, request, route.pluginName);
      return new Response(null, {
        status: 302,
        headers: {
          location: targetUrl,
          "cache-control": "no-store",
          "x-fuyu-stats-counted": counted ? "1" : "0",
        },
      });
    }

    return jsonResponse({ error: "Not Found" }, 404);
  };
}
