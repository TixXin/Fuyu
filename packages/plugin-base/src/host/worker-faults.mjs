import { SOURCE } from "./sources-key.mjs";
import { probeStall } from "./worker-stall.mjs";

export const DEFAULT_QUARANTINE_TTL_MS = 15_000;
export const DEFAULT_UNATTRIBUTED_WINDOW_MS = 60_000;
export const DEFAULT_OFFICIAL_MAX_QUARANTINE_SLOTS = 1;
export const DEFAULT_THIRD_PARTY_MAX_QUARANTINE_SLOTS = 2;

export class ExpiringQuarantine {
  constructor({ now = Date.now, ttlMs = DEFAULT_QUARANTINE_TTL_MS, onExpire = null } = {}) {
    this.now = now;
    this.ttlMs = Math.max(200, ttlMs);
    this.onExpire = onExpire;
    this.entries = new Map();
    this.buckets = new Map();
    this.reclaimTimer = null;
  }

  prune() {
    const now = this.now();
    let removed = false;
    for (const [id, untilAt] of [...this.entries.entries()]) {
      if (untilAt <= now) {
        this.entries.delete(id);
        this.buckets.delete(id);
        removed = true;
      }
    }
    if (this.entries.size === 0) this.clearTimer();
    return removed;
  }

  armTimer() {
    if (this.reclaimTimer || !this.onExpire || this.entries.size === 0) return;
    this.reclaimTimer = setTimeout(() => {
      this.reclaimTimer = null;
      if (this.prune()) this.onExpire();
      else if (this.entries.size > 0) this.armTimer();
    }, this.ttlMs);
    this.reclaimTimer.unref?.();
  }

  clearTimer() {
    if (this.reclaimTimer) {
      clearTimeout(this.reclaimTimer);
      this.reclaimTimer = null;
    }
  }

  add(plugin, bucket = null) {
    this.entries.set(plugin, this.now() + this.ttlMs);
    if (bucket === null) this.buckets.delete(plugin);
    else this.buckets.set(plugin, bucket);
    this.armTimer();
    return this;
  }

  delete(plugin) {
    this.buckets.delete(plugin);
    const ok = this.entries.delete(plugin);
    if (this.entries.size === 0) this.clearTimer();
    return ok;
  }

  clear() {
    this.entries.clear();
    this.buckets.clear();
    this.clearTimer();
  }

  has(plugin) {
    this.prune();
    return this.entries.has(plugin);
  }

  bucketOf(plugin) {
    this.prune();
    return this.buckets.get(plugin) ?? null;
  }

  get size() {
    this.prune();
    return this.entries.size;
  }

  [Symbol.iterator]() {
    this.prune();
    return this.entries.keys();
  }
}

export function sanitizeWorkerLog(slot, params, entryOfId) {
  if (!params || typeof params !== "object") return null;
  const assigned = slot?.assigned ?? new Set();
  const validPlugin = typeof params.plugin === "string" && assigned.has(params.plugin) ? params.plugin : null;
  let name = typeof params.name === "string" && params.name ? params.name : (validPlugin ?? `worker-${slot?.id ?? 0}`);
  const impersonatesOtherInSlot = validPlugin && name !== validPlugin && assigned.has(name);
  const impersonatesExternal = !assigned.has(name) && (Boolean(entryOfId?.(name)) || name.startsWith("@"));
  if (impersonatesOtherInSlot || impersonatesExternal) {
    name = validPlugin ?? `worker-${slot?.id ?? 0}`;
  }
  const clean = {
    at: typeof params.at === "number" ? params.at : Date.now(),
    type: params.type ?? "info",
    name,
    text: String(params.text ?? ""),
  };
  if (validPlugin) clean.plugin = validPlugin;
  return clean;
}

export function checkWorkerHeartbeats(pool) {
  if (pool.stopped) return;
  const now = performance.now();
  for (const slot of [...pool.slots.values()]) {
    if (slot.terminated) continue;
    const beat = Atomics.load(slot.sharedView, 0);
    if (slot.assigned.size === 0) {
      slot.stall.reset(now, beat);
      continue;
    }
    const verdict = slot.stall.check(now, beat);
    if (!verdict) {
      probeStall(slot);
      continue;
    }
    const { silentMs, burnedMs } = slot.stall;
    handleWorkerSlotCrash(
      pool,
      slot,
      verdict === "spin" ? "hang" : "blocked",
      `worker event loop did not respond for ${Math.round(silentMs)} ms and used ${Math.round(burnedMs)} ms of CPU`,
    );
  }
}

export function recordUnattributedCrash(pool, domain, survivors) {
  const now = pool.now();
  const windowMs = pool.unattributedWindowMs ?? DEFAULT_UNATTRIBUTED_WINDOW_MS;
  const prev = (pool.unattributedHistory.get(domain) ?? []).filter((at) => now - at < windowMs);
  prev.push(now);
  pool.unattributedHistory.set(domain, prev);
  if (domain === "official" && prev.length === 1 && !survivors.some((id) => pool.quarantined.has(id))) {
    return;
  }
  for (const id of [...pool.quarantined]) {
    if (pool.domainOfEntry(id) === domain && !survivors.includes(id)) {
      pool.quarantined.delete(id);
    }
  }
  const sorted = [...survivors].sort();
  const mid = Math.max(1, Math.floor(sorted.length / 2));
  sorted.forEach((id, idx) => {
    pool.quarantined.add(id, idx < mid ? 0 : 1);
  });
}

export function handleWorkerSlotCrash(pool, slot, kind, detail) {
  if (slot.terminated) return;
  const activeCandidate = pool.indexToPlugin.get(Atomics.load(slot.sharedView, 1)) ?? null;
  const assigned = [...slot.assigned];
  let culprit = activeCandidate && slot.assigned.has(activeCandidate) ? activeCandidate : null;
  if (!culprit && assigned.length === 1) culprit = assigned[0];
  const quotaMb = (slot.domain === "official" ? pool.officialResourceLimits : pool.resourceLimits).maxOldGenerationSizeMb;
  void pool.terminateSlot(slot.id);
  if (culprit && kind === "blocked" && !pool.strikes.add(culprit, pool.now())) {
    pool.quarantined.add(culprit);
    pool.logs?.push({
      at: pool.now(),
      type: "warn",
      name: culprit,
      plugin: culprit,
      text: `${detail}; it starts again in a worker of its own`,
    });
  } else if (culprit && kind === "oom" && assigned.length > 1 && !pool.oomSuspects.has(culprit)) {
    pool.oomSuspects.add(culprit);
    pool.quarantined.add(culprit);
    pool.logs?.push({
      at: pool.now(),
      type: "warn",
      name: culprit,
      plugin: culprit,
      text: `shared worker exceeded its heap quota (${quotaMb} MB) while ${culprit} was active; isolating it to verify`,
    });
  } else if (culprit) {
    pool.strikes.forget(culprit);
    pool.oomSuspects.delete(culprit);
    pool.quarantined.delete(culprit);
    for (const peer of assigned) {
      if (peer !== culprit && slot.domain === "official") pool.quarantined.delete(peer);
    }
    disableWorkerCulprit(pool, culprit, kind === "blocked" ? "hang" : kind, detail, quotaMb);
  } else if (assigned.length > 1) {
    recordUnattributedCrash(pool, slot.domain, assigned);
  }
  void pool.requestSync();
}

export function disableWorkerCulprit(pool, pluginId, kind, detail, quotaMb = pool.resourceLimits.maxOldGenerationSizeMb) {
  const reason =
    kind === "hang"
      ? `worker thread stopped responding (${detail}); paused until Fuyu restarts`
      : kind === "oom"
        ? `worker thread exceeded its heap quota (${quotaMb} MB); paused until Fuyu restarts`
        : `worker thread exited unexpectedly (${detail}); paused until Fuyu restarts`;
  pool.gate?.block(pluginId, {
    state: "auto-disabled",
    at: pool.now(),
    blocked: { by: kind, quotaMb, hangMs: pool.hangTimeoutMs },
    reason,
  });
  const displayName = pool.entryOfId(pluginId)?.options?.[SOURCE]?.displayName ?? null;
  void pool.faultNotifier?.notify({ pluginId, displayName, kind });
}

export async function consolidateExcessDomainSlots(pool, remoteServices, remoteSeams) {
  pool.quarantined.prune();
  for (const domain of ["official", "third-party"]) {
    const baseMax = domain === "official" ? pool.maxOfficialWorkers : pool.maxWorkers;
    const hasDomainQuarantine = [...pool.quarantined].some((id) => pool.domainOfEntry(id) === domain);
    if (hasDomainQuarantine) continue;
    const domainSlots = [...pool.slots.values()].filter((s) => !s.terminated && s.domain === domain);
    if (domainSlots.length <= baseMax) continue;
    const sorted = [...domainSlots].sort((a, b) => b.assigned.size - a.assigned.size || a.id - b.id);
    const keepers = sorted.slice(0, baseMax);
    const excess = sorted.slice(baseMax);
    const maxPerSlot = domain === "official" ? pool.maxPluginsPerOfficialWorker : pool.maxPluginsPerWorker;
    const freeCapacity = keepers.reduce((sum, s) => sum + Math.max(0, maxPerSlot - s.assigned.size), 0);
    let movedCount = 0;
    for (const slot of excess) {
      if (slot.assigned.size === 0 || movedCount + slot.assigned.size > freeCapacity) continue;
      movedCount += slot.assigned.size;
      if (slot.assignedKey) {
        await slot.call("worker.assign", { plugins: [], remoteServices, remoteSeams }).catch(() => null);
      }
      await pool.terminateSlot(slot.id);
    }
  }
}
