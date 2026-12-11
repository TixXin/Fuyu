import { readFileSync, statSync } from "node:fs";

export const DIRECT = "GitHub";
export const MIRROR_PREFIXES = Object.freeze([
  "https://gh-proxy.org/",
  "https://gh-proxy.com/",
  "https://ghproxy.net/",
  "https://ghfast.top/",
  "https://hk.gh-proxy.org/",
]);
export const PREFERRED_FOR_MS = 10 * 60 * 1000;
export const MIRRORS_FILE_NAME = "github-mirrors.json";

const GITHUB_HOSTS = new Set([
  "github.com",
  "raw.githubusercontent.com",
  "objects.githubusercontent.com",
  "release-assets.githubusercontent.com",
  "codeload.github.com",
]);

const MIRROR_ENTRIES = Object.freeze([
  Object.freeze({ name: DIRECT, prefix: "" }),
  ...MIRROR_PREFIXES.map((prefix) => Object.freeze({ name: prefix.replace(/^https:\/\//, "").replace(/\/$/, ""), prefix })),
]);
const ENTRY_BY_NAME = new Map(MIRROR_ENTRIES.map((entry) => [entry.name, entry]));

function sourceError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
}

export function isGithubUrl(url) {
  try {
    const parsed = new URL(url);
    return parsed.protocol === "https:" && GITHUB_HOSTS.has(parsed.hostname.toLowerCase());
  } catch {
    return false;
  }
}

export function normalizeMirrorPolicy(raw) {
  if (!raw || typeof raw !== "object") {
    return { enabled: true, mode: "auto", fixedId: null, probed: [] };
  }
  const enabled = raw.enabled !== false;
  const mode = raw.mode === "fixed" ? "fixed" : "auto";
  const fixedCandidate = typeof raw.fixedId === "string" && ENTRY_BY_NAME.has(raw.fixedId) ? raw.fixedId : null;
  const fixedId = mode === "fixed" ? (fixedCandidate ?? MIRROR_ENTRIES[1].name) : fixedCandidate;
  const seen = new Set();
  const probed = [];
  if (Array.isArray(raw.probed)) {
    for (const item of raw.probed) {
      if (!item || typeof item !== "object" || typeof item.id !== "string") continue;
      if (!ENTRY_BY_NAME.has(item.id) || seen.has(item.id)) continue;
      seen.add(item.id);
      probed.push({
        id: item.id,
        ok: item.ok === true,
        latencyMs: typeof item.latencyMs === "number" && Number.isFinite(item.latencyMs) ? item.latencyMs : null,
      });
    }
  }
  return { enabled, mode, fixedId, probed };
}

export function orderedSourceNames(policy) {
  const normalized = normalizeMirrorPolicy(policy);
  if (!normalized.enabled) return [DIRECT];
  const ranked = MIRROR_ENTRIES.map((entry, index) => ({ name: entry.name, index }));
  const probeMap = new Map(normalized.probed.map((item) => [item.id, item]));
  if (probeMap.size > 0) {
    ranked.sort((a, b) => {
      const pa = probeMap.get(a.name);
      const pb = probeMap.get(b.name);
      const rank = (p) => (!p ? 1 : p.ok ? 0 : 2);
      const ra = rank(pa);
      const rb = rank(pb);
      if (ra !== rb) return ra - rb;
      if (ra === 0) {
        const la = pa.latencyMs ?? Number.MAX_SAFE_INTEGER;
        const lb = pb.latencyMs ?? Number.MAX_SAFE_INTEGER;
        if (la !== lb) return la - lb;
      }
      return a.index - b.index;
    });
  }
  const names = ranked.map((entry) => entry.name);
  if (normalized.mode === "fixed" && normalized.fixedId) {
    const rest = names.filter((name) => name !== normalized.fixedId);
    return [normalized.fixedId, ...rest];
  }
  return names;
}

export function sourcesFor(url, policy = null) {
  if (!isGithubUrl(url)) return [{ name: DIRECT, prefix: "" }];
  return orderedSourceNames(policy).map((name) => ({ ...ENTRY_BY_NAME.get(name) }));
}

function createPolicyReader(mirrorsFile, fixedPolicy) {
  if (typeof fixedPolicy === "function") return fixedPolicy;
  if (fixedPolicy && typeof fixedPolicy === "object") return () => fixedPolicy;
  if (typeof mirrorsFile !== "string" || !mirrorsFile) return () => null;
  let cachedMtime = -1;
  let cachedPolicy = null;
  return () => {
    try {
      const mtime = statSync(mirrorsFile).mtimeMs;
      if (mtime === cachedMtime) return cachedPolicy;
      cachedMtime = mtime;
      cachedPolicy = normalizeMirrorPolicy(JSON.parse(readFileSync(mirrorsFile, "utf8")));
      return cachedPolicy;
    } catch {
      cachedMtime = -1;
      cachedPolicy = null;
      return null;
    }
  };
}

export function createMarketDownloader({ fetchImpl, now = () => Date.now(), preferredForMs = PREFERRED_FOR_MS, mirrorsFile = null, policy = null, directOnly = null } = {}) {
  const readPolicy = createPolicyReader(mirrorsFile, policy);
  let preferred = null;
  let last = null;
  let lastPolicyKey = "";

  const ordered = (url) => {
    const activePolicy = readPolicy();
    const normalized = normalizeMirrorPolicy(activePolicy);
    const key = JSON.stringify(normalized);
    if (key !== lastPolicyKey) {
      lastPolicyKey = key;
      preferred = null;
    }
    const list = sourcesFor(url, normalized);
    if (normalized.mode === "fixed" || !normalized.enabled) return list;
    if (!preferred || now() - preferred.at > preferredForMs) return list;
    const first = list.find((source) => source.name === preferred.name);
    return first ? [first, ...list.filter((source) => source !== first)] : list;
  };

  const readBytes = async (res, maxBytes, onProgress, fail) => {
    const reader = typeof onProgress === "function" ? res.body?.getReader?.() : null;
    if (!reader) return Buffer.from(await res.arrayBuffer());
    const chunks = [];
    let received = 0;
    onProgress(0);
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      received += value.byteLength;
      if (typeof maxBytes === "number" && received > maxBytes) {
        await reader.cancel().catch(() => undefined);
        throw fail("too-large", `sent more than ${maxBytes} bytes`);
      }
      chunks.push(Buffer.from(value.buffer, value.byteOffset, value.byteLength));
      onProgress(received);
    }
    return Buffer.concat(chunks, received);
  };

  const get = async (source, url, { timeoutMs, as = "text", maxBytes, onProgress } = {}) => {
    const fail = (code, message) => Object.assign(sourceError(code, message), { source: source.name });
    if (typeof fetchImpl !== "function") throw fail("network", "no network access");
    const target = source.prefix && isGithubUrl(url) ? `${source.prefix}${url}` : url;
    const controller = new AbortController();
    const timer = typeof timeoutMs === "number" ? setTimeout(() => controller.abort(), timeoutMs) : null;
    timer?.unref?.();
    try {
      const res = await fetchImpl(target, { signal: controller.signal });
      if (res?.status === 404) return { missing: true };
      if (!res?.ok) throw fail("network", `answered ${res?.status ?? "nothing"}`);
      if (as === "bytes") {
        const bytes = await readBytes(res, maxBytes, onProgress, fail);
        if (typeof maxBytes === "number" && bytes.length > maxBytes) throw fail("too-large", `sent more than ${maxBytes} bytes`);
        return { missing: false, bytes };
      }
      return { missing: false, text: await res.text() };
    } catch (error) {
      if (error?.source === source.name) throw error;
      throw fail("network", controller.signal.aborted ? "timed out" : `could not be reached (${String(error?.message ?? error)})`);
    } finally {
      if (timer) clearTimeout(timer);
    }
  };

  const run = async (url, attempt, what = "the file", { mirrors = true } = {}) => {
    const failures = [];
    const viaMirrors = mirrors && !(typeof directOnly === "function" && directOnly(url));
    for (const source of viaMirrors ? ordered(url) : [{ name: DIRECT, prefix: "" }]) {
      try {
        const value = await attempt({ name: source.name, get: (target, options) => get(source, target, options) });
        const at = now();
        preferred = { name: source.name, at };
        last = { name: source.name, at };
        return value;
      } catch (error) {
        failures.push({ source: source.name, error });
      }
    }
    const telling = failures.find((failure) => typeof failure.error?.code === "string" && failure.error.code !== "network") ?? failures[0];
    const tried = failures.map((failure) => failure.source);
    const summary = failures.map((failure) => `${failure.source}: ${String(failure.error?.message ?? failure.error)}`).join("; ");
    throw sourceError(typeof telling?.error?.code === "string" ? telling.error.code : "network", `Could not get ${what} (${summary})`, { ...(telling?.error?.data ?? {}), tried });
  };

  return { run, last: () => last };
}
