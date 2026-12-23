import { readFileSync, statSync } from "node:fs";
import { createKeptPart, requestFrom } from "./keptPart.mjs";
import { CLAIM_BYTES, MAX_RACING, raceSources, SILENT_MS } from "./sourceRace.mjs";

export const DIRECT = "GitHub";
export const MIRROR_PREFIXES = Object.freeze([
  "https://gh-proxy.org/",
  "https://gh-proxy.com/",
  "https://hk.gh-proxy.org/",
  "https://ghproxy.net/",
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

export function createMarketDownloader({ fetchImpl, now = () => Date.now(), preferredForMs = PREFERRED_FOR_MS, mirrorsFile = null, policy = null, directOnly = null, silentMs = SILENT_MS, pace = {} } = {}) {
  const readPolicy = createPolicyReader(mirrorsFile, policy);
  let preferred = null;
  let last = null;
  let lastPolicyKey = "";
  let scouting = null;

  const ordered = (url, keepPreferred) => {
    const normalized = normalizeMirrorPolicy(readPolicy());
    const key = JSON.stringify(normalized);
    if (key !== lastPolicyKey) {
      lastPolicyKey = key;
      preferred = null;
    }
    const list = sourcesFor(url, normalized);
    if (normalized.mode === "fixed" || !normalized.enabled) return { list, hedge: false, proven: true };
    const known = preferred && (keepPreferred || now() - preferred.at <= preferredForMs) ? list.find((source) => source.name === preferred.name) : null;
    return { list: known ? [known, ...list.filter((source) => source !== known)] : list, hedge: true, proven: Boolean(known) };
  };

  const readKeptBytes = async (res, start, { maxBytes, onProgress, onActivity, fail, lane, kept }) => {
    const reader = res.body?.getReader?.();
    if (!reader) return { bytes: Buffer.from(await res.arrayBuffer()), streamed: null };
    const head = [];
    let streamed = 0;
    let skip = kept.size() - start;
    let claimed = false;
    const keep = (chunk) => {
      const cut = Math.min(skip, chunk.length);
      skip -= cut;
      if (cut < chunk.length) kept.add(chunk.subarray(cut));
      onProgress?.(kept.size());
    };
    const claim = () => {
      if (!lane.claim()) throw fail("network", "another source answered first");
      claimed = true;
      onProgress?.(kept.size());
      for (const chunk of head.splice(0)) keep(chunk);
    };
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      onActivity(value.byteLength);
      streamed += value.byteLength;
      if (typeof maxBytes === "number" && start + streamed > maxBytes) {
        await reader.cancel().catch(() => undefined);
        throw fail("too-large", `sent more than ${maxBytes} bytes`);
      }
      const chunk = Buffer.from(value.buffer, value.byteOffset, value.byteLength);
      if (claimed) {
        keep(chunk);
        continue;
      }
      head.push(chunk);
      if (streamed > CLAIM_BYTES) claim();
    }
    if (!claimed && start === 0) return { bytes: Buffer.concat(head, streamed), streamed };
    if (!claimed) claim();
    return { bytes: kept.bytes(), streamed };
  };

  const readStreamBytes = async (res, maxBytes, onProgress, onActivity, fail) => {
    const reader = res.body?.getReader?.();
    if (!reader) return Buffer.from(await res.arrayBuffer());
    const chunks = [];
    let received = 0;
    onProgress?.(0);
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
      onProgress?.(received);
    }
    return Buffer.concat(chunks, received);
  };

  const get = async (source, url, { timeoutMs, stallTimeoutMs, as = "text", maxBytes, onProgress } = {}, lane = null, kept = null) => {
    const fail = (code, message, answered = false) => Object.assign(sourceError(code, message), { source: source.name, answered });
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
    const onActivity = (bytes) => {
      armStall();
      if (kept && bytes) lane.received(bytes);
      else lane?.moved();
    };
    const onLaneAbort = () => controller.abort();
    lane?.signal.addEventListener("abort", onLaneAbort, { once: true });
    armStall();
    try {
      const request = (headers) => fetchImpl(target, { signal: controller.signal, ...(headers ? { headers } : {}) });
      const { res, start } = kept ? await requestFrom(request, kept.size()) : { res: await request(null), start: 0 };
      onActivity();
      if (res?.status === 404) {
        lane?.missing();
        return { missing: true };
      }
      if (!res?.ok) throw fail("network", `answered ${res?.status ?? "nothing"}`, Boolean(res));
      const expectedLen = expectedContentLength(res.headers);
      if (as === "bytes" && kept) {
        const { bytes, streamed } = await readKeptBytes(res, start, { maxBytes, onProgress, onActivity, fail, lane, kept });
        if (typeof maxBytes === "number" && bytes.length > maxBytes) throw fail("too-large", `sent more than ${maxBytes} bytes`);
        if (expectedLen !== null && (streamed ?? bytes.length) < expectedLen) throw fail("network", `stream truncated (${streamed ?? bytes.length}/${expectedLen} bytes)`, true);
        return { missing: false, bytes };
      }
      if (as === "bytes") {
        const bytes = await readStreamBytes(res, maxBytes, onProgress, onActivity, fail);
        if (typeof maxBytes === "number" && bytes.length > maxBytes) throw fail("too-large", `sent more than ${maxBytes} bytes`);
        if (expectedLen !== null && bytes.length < expectedLen) throw fail("network", `stream truncated (${bytes.length}/${expectedLen} bytes)`, true);
        return { missing: false, bytes };
      }
      if (res.body?.getReader) {
        const bytes = await readStreamBytes(res, maxBytes, null, onActivity, fail);
        if (expectedLen !== null && bytes.length < expectedLen) throw fail("network", `stream truncated (${bytes.length}/${expectedLen} bytes)`, true);
        return { missing: false, text: bytes.toString("utf8") };
      }
      const text = await res.text();
      if (expectedLen !== null && Buffer.byteLength(text, "utf8") < expectedLen) throw fail("network", `stream truncated (${Buffer.byteLength(text, "utf8")}/${expectedLen} bytes)`, true);
      return { missing: false, text };
    } catch (error) {
      if (error?.source === source.name) throw error;
      throw fail("network", controller.signal.aborted ? (abortReason ?? "timed out") : `could not be reached (${String(error?.message ?? error)})`);
    } finally {
      lane?.signal.removeEventListener("abort", onLaneAbort);
      if (totalTimer) clearTimeout(totalTimer);
      if (stallTimer) clearTimeout(stallTimer);
    }
  };

  const fromOnlySource = async (source, attempt, retries) => {
    for (let left = retries; ; left -= 1) {
      try {
        return { ok: true, value: await attempt({ name: source.name, get: (target, options) => get(source, target, options) }), source };
      } catch (error) {
        if (left <= 0 || error?.code !== "network") return { ok: false, failures: [{ source: source.name, error }] };
      }
    }
  };

  const attemptKeeping = async (source, lane, attempt, kept) => {
    const once = () => attempt({ name: source.name, get: (target, options) => get(source, target, options, lane, kept) });
    const before = kept?.size() ?? 0;
    try {
      return await once();
    } catch (error) {
      const holding = kept && error?.code !== "network" && lane.holding();
      if (holding) kept.clear();
      if (!holding || before === 0) throw error;
      return once();
    }
  };

  const run = async (url, attempt, what = "the file", { mirrors = true, stage = null, singleSourceRetries = 1, exclusive = false, scout = false } = {}) => {
    const viaMirrors = mirrors && !(typeof directOnly === "function" && directOnly(url));
    const pick = () => (viaMirrors ? ordered(url, scout) : { list: [{ name: DIRECT, prefix: "" }], hedge: false, proven: true });
    let { list, hedge, proven } = pick();
    let release = null;
    const scouts = scout && list.length > 1;
    if (scouts && !proven) {
      while (scouting && !proven) {
        const outcome = await scouting;
        if (outcome) throw outcome;
        ({ list, hedge, proven } = pick());
      }
      if (!proven) {
        scouting = new Promise((resolve) => {
          release = (error) => {
            scouting = null;
            resolve(error);
          };
        });
      }
    }
    let unreachable = null;
    const kept = exclusive ? createKeptPart() : null;
    try {
      const outcome = list.length === 1
        ? await fromOnlySource(list[0], attempt, singleSourceRetries)
        : await raceSources(list, (source, lane) => attemptKeeping(source, lane, attempt, kept), { ...pace, hedge, silentMs, maxRacing: scout ? 2 : MAX_RACING });
      if (outcome.ok) {
        const at = now();
        if (list.length > 1) preferred = { name: outcome.directLively ? DIRECT : outcome.source.name, at };
        last = { name: outcome.source.name, at };
        return outcome.value;
      }
      const error = exhausted(outcome.failures, what, stage);
      if (outcome.failures.every((failure) => failure.error?.code === "network" && !failure.error.answered)) unreachable = error;
      throw error;
    } finally {
      release?.(unreachable);
    }
  };

  const exhausted = (failures, what, stage) => {
    const telling = failures.find((failure) => typeof failure.error?.code === "string" && failure.error.code !== "network") ?? failures[0];
    const tried = failures.map((failure) => failure.source);
    const summary = failures.map((failure) => `${failure.source}: ${String(failure.error?.message ?? failure.error)}`).join("; ");
    const data = { ...(telling?.error?.data ?? {}), tried, ...(stage ? { stage } : {}) };
    return sourceError(typeof telling?.error?.code === "string" ? telling.error.code : "network", `Could not get ${what} (${summary})`, data);
  };

  return { run, last: () => last };
}
