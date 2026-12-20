import { readFileSync, statSync } from "node:fs";

export const DIRECT = "GitHub";
export const MIRROR_PREFIXES = Object.freeze([
  "https://gh-proxy.org/",
  "https://gh-proxy.com/",
  "https://hk.gh-proxy.org/",
  "https://ghproxy.net/",
  "https://ghfast.top/",
]);
export const PREFERRED_FOR_MS = 10 * 60 * 1000;
export const DEFAULT_STALL_TIMEOUT_MS = 15 * 1000;
export const MIRRORS_FILE_NAME = "github-mirrors.json";
export const DOWNLOAD_STAGES = Object.freeze({
  INDEX: "market-index",
  PACKAGE: "market-package",
  REVOCATIONS: "market-revocations",
  ACTION: "market-action",
  MEDIA: "market-media",
});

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
  const err = Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
  if (typeof data?.stage === "string") err.stage = data.stage;
  return err;
}

export function isGithubUrl(url) {
  try {
    const parsed = new URL(url);
    return parsed.protocol === "https:" && GITHUB_HOSTS.has(parsed.hostname.toLowerCase());
  } catch {
    return false;
  }
}

export function expectedContentLength(headers) {
  if (!headers || typeof headers.get !== "function") return null;
  if (headers.get("content-encoding")) return null;
  const raw = headers.get("content-length");
  if (typeof raw !== "string" || !/^\d+$/.test(raw.trim())) return null;
  const parsed = Number(raw.trim());
  return Number.isSafeInteger(parsed) && parsed >= 0 ? parsed : null;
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

  const readStreamBytes = async (res, maxBytes, onProgress, onActivity, fail) => {
    const reader = res.body?.getReader?.();
    if (!reader) return Buffer.from(await res.arrayBuffer());
    const chunks = [];
    let received = 0;
    if (typeof onProgress === "function") onProgress(0);
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      onActivity();
      received += value.byteLength;
      if (typeof maxBytes === "number" && received > maxBytes) {
        await reader.cancel().catch(() => undefined);
        throw fail("too-large", `sent more than ${maxBytes} bytes`);
      }
      chunks.push(Buffer.from(value.buffer, value.byteOffset, value.byteLength));
      if (typeof onProgress === "function") onProgress(received);
    }
    return Buffer.concat(chunks, received);
  };

  const get = async (source, url, { timeoutMs, stallTimeoutMs, as = "text", maxBytes, onProgress } = {}) => {
    const fail = (code, message) => Object.assign(sourceError(code, message), { source: source.name });
    if (typeof fetchImpl !== "function") throw fail("network", "no network access");
    const target = source.prefix && isGithubUrl(url) ? `${source.prefix}${url}` : url;
    const controller = new AbortController();
    let abortReason = null;
    const resolvedStallMs = typeof stallTimeoutMs === "number"
      ? stallTimeoutMs
      : (typeof timeoutMs === "number" ? Math.min(timeoutMs, DEFAULT_STALL_TIMEOUT_MS) : 0);
    const totalTimer = typeof timeoutMs === "number" && timeoutMs > 0
      ? setTimeout(() => {
        abortReason = "timed out";
        controller.abort();
      }, timeoutMs)
      : null;
    totalTimer?.unref?.();
    let stallTimer = null;
    const armStall = () => {
      if (stallTimer) clearTimeout(stallTimer);
      if (resolvedStallMs > 0) {
        stallTimer = setTimeout(() => {
          abortReason = "stalled";
          controller.abort();
        }, resolvedStallMs);
        stallTimer.unref?.();
      }
    };
    armStall();
    try {
      const res = await fetchImpl(target, { signal: controller.signal });
      armStall();
      if (res?.status === 404) return { missing: true };
      if (!res?.ok) throw fail("network", `answered ${res?.status ?? "nothing"}`);
      const expectedLen = expectedContentLength(res.headers);
      if (as === "bytes") {
        const bytes = await readStreamBytes(res, maxBytes, onProgress, armStall, fail);
        if (typeof maxBytes === "number" && bytes.length > maxBytes) throw fail("too-large", `sent more than ${maxBytes} bytes`);
        if (expectedLen !== null && bytes.length < expectedLen) throw fail("network", `stream truncated (${bytes.length}/${expectedLen} bytes)`);
        return { missing: false, bytes };
      }
      if (res.body?.getReader) {
        const bytes = await readStreamBytes(res, maxBytes, null, armStall, fail);
        if (expectedLen !== null && bytes.length < expectedLen) throw fail("network", `stream truncated (${bytes.length}/${expectedLen} bytes)`);
        return { missing: false, text: bytes.toString("utf8") };
      }
      const text = await res.text();
      if (expectedLen !== null && Buffer.byteLength(text, "utf8") < expectedLen) throw fail("network", `stream truncated (${Buffer.byteLength(text, "utf8")}/${expectedLen} bytes)`);
      return { missing: false, text };
    } catch (error) {
      if (error?.source === source.name) throw error;
      throw fail("network", controller.signal.aborted ? (abortReason ?? "timed out") : `could not be reached (${String(error?.message ?? error)})`);
    } finally {
      if (totalTimer) clearTimeout(totalTimer);
      if (stallTimer) clearTimeout(stallTimer);
    }
  };

  const run = async (url, attempt, what = "the file", { mirrors = true, stage = null, singleSourceRetries = 1 } = {}) => {
    const failures = [];
    const viaMirrors = mirrors && !(typeof directOnly === "function" && directOnly(url));
    const list = viaMirrors ? ordered(url) : [{ name: DIRECT, prefix: "" }];
    const maxAttemptsPerSource = list.length === 1 && singleSourceRetries > 0 ? 1 + singleSourceRetries : 1;
    for (const source of list) {
      for (let attemptIndex = 0; attemptIndex < maxAttemptsPerSource; attemptIndex += 1) {
        try {
          const value = await attempt({ name: source.name, get: (target, options) => get(source, target, options) });
          const at = now();
          preferred = { name: source.name, at };
          last = { name: source.name, at };
          return value;
        } catch (error) {
          const canRetry = attemptIndex + 1 < maxAttemptsPerSource && error?.code === "network";
          if (!canRetry) {
            failures.push({ source: source.name, error });
            break;
          }
        }
      }
    }
    const telling = failures.find((failure) => typeof failure.error?.code === "string" && failure.error.code !== "network") ?? failures[0];
    const tried = failures.map((failure) => failure.source);
    const summary = failures.map((failure) => `${failure.source}: ${String(failure.error?.message ?? failure.error)}`).join("; ");
    const data = { ...(telling?.error?.data ?? {}), tried, ...(stage ? { stage } : {}) };
    throw sourceError(typeof telling?.error?.code === "string" ? telling.error.code : "network", `Could not get ${what} (${summary})`, data);
  };

  return { run, last: () => last };
}
