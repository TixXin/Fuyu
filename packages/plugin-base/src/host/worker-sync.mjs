import { subscriberId } from "./service-interest.mjs";
import { serializeWorkerEntry } from "./tiers.mjs";
import { consolidateExcessDomainSlots } from "./worker-faults.mjs";

export const WORKER_DOMAINS = Object.freeze(["third-party", "official"]);
export const WORKER_WINDOW = "worker";
const FIRST_RETRY_MS = 1_000;
const MAX_RETRY_MS = 60_000;

export class WorkerSync {
  constructor(pool) {
    this.pool = pool;
    this.lanes = new Map(WORKER_DOMAINS.map((domain) => [domain, { running: null, queued: false, left: [], retryMs: FIRST_RETRY_MS, retry: null }]));
  }

  async request(domains = WORKER_DOMAINS) {
    await Promise.all(domains.map((domain) => this.requestDomain(domain)));
    const running = () => domains.map((domain) => this.lanes.get(domain).running).filter(Boolean);
    while (running().length > 0) await Promise.all(running());
  }

  background(domains = WORKER_DOMAINS) {
    for (const domain of domains) {
      this.requestDomain(domain).then(
        () => (this.lanes.get(domain).retryMs = FIRST_RETRY_MS),
        (error) => this.retryLater(domain, error),
      );
    }
  }

  retryLater(domain, error) {
    const lane = this.lanes.get(domain);
    if (this.pool.stopped || lane.retry) return;
    const waitMs = lane.retryMs;
    lane.retryMs = Math.min(waitMs * 2, MAX_RETRY_MS);
    lane.retry = setTimeout(() => {
      lane.retry = null;
      this.background([domain]);
    }, waitMs);
    lane.retry.unref?.();
    this.pool.serviceHub?.root?.logger("worker pool").error(`the ${domain} worker domain did not start (${error?.message ?? error}); trying again in ${waitMs / 1000} s`);
  }

  stop() {
    for (const lane of this.lanes.values()) {
      clearTimeout(lane.retry);
      lane.retry = null;
    }
  }

  async idle() {
    await Promise.allSettled([...this.lanes.values()].map((lane) => lane.running));
  }

  requestDomain(domain) {
    const lane = this.lanes.get(domain);
    if (this.pool.stopped) return Promise.resolve();
    if (lane.running) return ((lane.queued = true), lane.running);
    const loop = async () => {
      do {
        lane.queued = false;
        try {
          await this.run(domain, lane);
        } finally {
          for (const gone of lane.left.splice(0)) gone();
        }
      } while (lane.queued && !this.pool.stopped);
    };
    lane.running = loop().finally(() => {
      lane.running = null;
    });
    return lane.running;
  }

  evict(plugin, slot, lane) {
    const { pool } = this;
    lane.left.push(pool.departures.begin(plugin));
    pool.pluginToSlot.delete(plugin);
    pool.statuses.delete(plugin);
    pool.timersByPlugin.delete(plugin);
    pool.dropProvidersForPlugin(plugin);
    pool.serviceHub?.dropSubscriber?.(subscriberId(WORKER_WINDOW, plugin));
    pool.serviceHub?.root?.emit?.("plugin-base/remote-plugin-gone", plugin);
    slot?.assigned.delete(plugin);
    pool.closeWindows(plugin);
    if (pool.isManaged(plugin)) this.background([pool.domainOfEntry(plugin)]);
  }

  async run(domain, lane) {
    const { pool } = this;
    await consolidateExcessDomainSlots(pool, domain, pool.hostServiceNames(), pool.hostSeamNames());
    const active = new Set(pool.activeIds());
    for (const plugin of pool.adrift) {
      if (active.has(plugin)) continue;
      pool.adrift.delete(plugin);
      pool.closeWindows(plugin);
    }
    for (const [plugin, slotId] of [...pool.pluginToSlot.entries()]) {
      const slot = pool.slots.get(slotId);
      if (slot && slot.domain !== domain) continue;
      if (!slot || !active.has(plugin) || pool.domainOfEntry(plugin) !== domain) this.evict(plugin, slot, lane);
    }
    for (const plugin of active) {
      if (pool.domainOfEntry(plugin) !== domain || pool.pluginToSlot.has(plugin)) continue;
      const slot = await pool.pickOrCreateSlot(plugin);
      if (!slot || slot.terminated) continue;
      if (!pool.isManaged(plugin) || slot.domain !== pool.domainOfEntry(plugin)) {
        this.background();
        continue;
      }
      slot.assigned.add(plugin);
      pool.pluginToSlot.set(plugin, slot.id);
      pool.adrift.delete(plugin);
    }
    await Promise.all(this.assign(domain, lane));
    pool.changed();
  }

  startRound(slot, specs) {
    const { pool } = this;
    const builds = new Map(specs.map(({ id, entrySpec }) => [id, `${entrySpec?.options?.name ?? ""} ${entrySpec?.sourceMeta?.version ?? ""}`]));
    const round = (slot.round += 1);
    let replaced = false;
    for (const [id, build] of builds) {
      if (!slot.builds.has(id) || slot.builds.get(id) === build) continue;
      slot.replacing.set(id, round);
      const before = pool.statuses.get(id);
      replaced = pool.statuses.delete(id) || replaced;
      if (before?.state === "running") pool.serviceHub?.root?.emit?.("plugin-base/remote-plugin-gone", id);
    }
    for (const id of slot.replacing.keys()) if (!builds.has(id)) slot.replacing.delete(id);
    slot.builds = builds;
    if (replaced) pool.changed();
    return round;
  }

  assign(domain, lane) {
    const { pool } = this;
    const remoteServices = pool.hostServiceNames();
    const remoteSeams = pool.hostSeamNames();
    const seamsKey = JSON.stringify(remoteSeams);
    const updates = [];
    for (const [slotId, slot] of [...pool.slots.entries()]) {
      if (slot.domain !== domain) continue;
      for (const id of [...slot.assigned]) if (pool.domainOfEntry(id) !== domain) this.evict(id, slot, lane);
      if (slot.assigned.size === 0) {
        const cleanTask = slot.assignedKey ? slot.call("worker.assign", { plugins: [], remoteServices, remoteSeams }).catch(() => null) : Promise.resolve();
        updates.push(cleanTask.then(() => pool.terminateSlot(slotId)));
        continue;
      }
      const specs = [...slot.assigned].sort().map((id) => ({ id, entrySpec: serializeWorkerEntry(pool.entryOfId(id)) }));
      const key = `${seamsKey}|${JSON.stringify(specs.map(({ id, entrySpec }) => [id, entrySpec?.options?.name ?? "", entrySpec?.sourceMeta?.version ?? "", entrySpec?.options?.config ?? null]))}`;
      if (key === slot.assignedKey) continue;
      slot.assignedKey = key;
      slot.lastAssignAt = pool.now();
      const round = this.startRound(slot, specs);
      const plugins = specs.map(({ id, entrySpec }) => ({ id, index: pool.indexOf(id), entrySpec, snapshot: pool.lifecycle?.takeRawSnapshot?.(id) ?? null }));
      updates.push(slot.call("worker.assign", { plugins, remoteServices, remoteSeams, round }).catch(() => null));
    }
    return updates;
  }
}
