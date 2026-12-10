import { realpathSync } from "node:fs";
import inspector from "node:inspector";
import { fileURLToPath, pathToFileURL } from "node:url";
import { SOURCE } from "./sources.mjs";

export const DEFAULT_SAMPLING_INTERVAL = 65536;
const DELTA_WINDOW_MS = 60_000;
const MIN_DELTA_SPAN_MS = 10_000;
const MAX_HISTORY = 24;

let sharedSession = null;
let sharedRefs = 0;
let sharedStarting = null;

function post(session, method, params = {}) {
  return new Promise((resolve, reject) => {
    session.post(method, params, (error, result) => (error ? reject(error) : resolve(result)));
  });
}

async function acquireSession(samplingInterval) {
  if (sharedSession) {
    sharedRefs += 1;
    return sharedSession;
  }
  if (sharedStarting) {
    const session = await sharedStarting;
    if (session) sharedRefs += 1;
    return session;
  }
  sharedStarting = (async () => {
    const session = new inspector.Session();
    try {
      session.connect();
      await post(session, "HeapProfiler.enable");
      await post(session, "HeapProfiler.startSampling", { samplingInterval });
      sharedSession = session;
      return session;
    } catch {
      try {
        session.disconnect();
      } catch {}
      return null;
    } finally {
      sharedStarting = null;
    }
  })();
  const session = await sharedStarting;
  if (session) sharedRefs += 1;
  return session;
}

async function releaseSession() {
  if (sharedRefs <= 0) return;
  sharedRefs -= 1;
  if (sharedRefs > 0 || !sharedSession) return;
  const session = sharedSession;
  sharedSession = null;
  try {
    await post(session, "HeapProfiler.stopSampling");
  } catch {}
  try {
    session.disconnect();
  } catch {}
}

export function normalizeModuleUrl(raw) {
  if (typeof raw !== "string" || !raw) return "";
  let value = raw.split(/[?#]/, 1)[0];
  if (!value.startsWith("file://")) {
    if (/^[A-Za-z]:[\\/]/.test(value) || value.startsWith("/")) {
      try {
        value = pathToFileURL(value).href;
      } catch {
        return "";
      }
    } else {
      return "";
    }
  }
  try {
    value = decodeURIComponent(value);
  } catch {}
  value = value.replace(/\\/g, "/");
  return value.replace(/^(file:\/\/\/)([A-Z]):/, (_, prefix, drive) => `${prefix}${drive.toLowerCase()}:`);
}

function toPrefixes(pathOrUrl, isDir) {
  if (typeof pathOrUrl !== "string" || !pathOrUrl) return [];
  const results = new Set();
  const add = (raw) => {
    const url = normalizeModuleUrl(raw);
    if (!url) return;
    results.add(isDir && !url.endsWith("/") ? `${url}/` : url);
  };
  add(pathOrUrl);
  try {
    const fsPath = pathOrUrl.startsWith("file://") ? fileURLToPath(pathOrUrl) : pathOrUrl;
    add(realpathSync(fsPath));
  } catch {}
  return [...results];
}

export function collectModuleRoots(ctx, internal) {
  const roots = [];
  if (!ctx?.loader) return roots;
  const baseUrl = typeof ctx.baseUrl === "string" && ctx.baseUrl ? ctx.baseUrl : null;
  for (const entry of ctx.loader.entries()) {
    if (internal?.has(entry.options.name)) continue;
    const id = entry.options?.id;
    if (!id) continue;
    const sourceRoot = entry.options?.[SOURCE]?.root;
    if (sourceRoot) {
      for (const prefix of toPrefixes(sourceRoot, true)) roots.push({ id, prefix, dir: true });
      continue;
    }
    const name = entry.options?.name;
    if (typeof name !== "string" || !name) continue;
    let resolved = name;
    if (baseUrl && (name.startsWith("./") || name.startsWith("../"))) {
      try {
        resolved = new URL(name, baseUrl).href;
      } catch {}
    }
    if (resolved.startsWith("file://") || resolved.startsWith("/") || /^[A-Za-z]:[\\/]/.test(resolved)) {
      for (const prefix of toPrefixes(resolved, false)) roots.push({ id, prefix, dir: false });
    }
  }
  roots.sort((a, b) => b.prefix.length - a.prefix.length);
  return roots;
}

export function matchUrlToModule(url, roots) {
  const normalized = normalizeModuleUrl(url);
  if (!normalized) return null;
  for (const root of roots) {
    if (root.dir) {
      if (normalized.startsWith(root.prefix)) return root.id;
    } else if (normalized === root.prefix) {
      return root.id;
    }
  }
  return null;
}

export function attributeSamplingProfile(profile, roots) {
  const totals = new Map();
  const head = profile?.head;
  if (!head || !roots.length) return totals;
  const walk = (node, inheritedOwner) => {
    const matched = matchUrlToModule(node.callFrame?.url, roots);
    const owner = matched ?? inheritedOwner;
    if (owner && node.selfSize > 0) {
      totals.set(owner, (totals.get(owner) ?? 0) + node.selfSize);
    }
    const children = node.children;
    if (!Array.isArray(children)) return;
    for (const child of children) walk(child, owner);
  };
  walk(head, null);
  return totals;
}

export function computeHeapDeltas(history, current, now) {
  const deltas = new Map();
  if (history.length === 0) return deltas;
  const cutoff = now - DELTA_WINDOW_MS;
  let baseline = history[0];
  for (const point of history) {
    if (point.at <= cutoff) baseline = point;
    else break;
  }
  if (now - baseline.at < MIN_DELTA_SPAN_MS) return deltas;
  for (const [id, bytes] of current) {
    const prev = baseline.bytes.get(id);
    if (prev !== undefined) deltas.set(id, bytes - prev);
  }
  return deltas;
}

export class MemorySampler {
  constructor({ samplingInterval = DEFAULT_SAMPLING_INTERVAL, enabled = true } = {}) {
    this.samplingInterval = samplingInterval;
    this.enabled = enabled;
    this.session = null;
    this.active = false;
    this.inFlight = null;
    this.latest = new Map();
    this.deltas = new Map();
    this.history = [];
  }

  async start() {
    if (!this.enabled || this.active) return this.active;
    const session = await acquireSession(this.samplingInterval);
    if (!session) return false;
    this.session = session;
    this.active = true;
    return true;
  }

  async sample(roots, now = Date.now()) {
    if (!this.active || !this.session) return null;
    if (this.inFlight) return this.inFlight;
    this.inFlight = (async () => {
      try {
        const result = await post(this.session, "HeapProfiler.getSamplingProfile");
        const bytes = attributeSamplingProfile(result?.profile, roots);
        this.deltas = computeHeapDeltas(this.history, bytes, now);
        this.latest = bytes;
        this.history.push({ at: now, bytes });
        const expireBefore = now - DELTA_WINDOW_MS * 2;
        while (this.history.length > MAX_HISTORY || (this.history.length > 2 && this.history[0].at < expireBefore)) {
          this.history.shift();
        }
        return bytes;
      } catch {
        return null;
      } finally {
        this.inFlight = null;
      }
    })();
    return this.inFlight;
  }

  snapshot() {
    if (!this.active) return null;
    return { bytes: this.latest, deltas: this.deltas };
  }

  async stop() {
    if (!this.active) return;
    this.active = false;
    this.session = null;
    await releaseSession();
  }
}
