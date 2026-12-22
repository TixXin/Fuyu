import { subscriberId } from "./service-interest.mjs";
import { serializeWorkerEntry } from "./tiers.mjs";
import { consolidateExcessDomainSlots } from "./worker-faults.mjs";

export const WORKER_DOMAINS = Object.freeze(["third-party", "official"]);
export const WORKER_WINDOW = "worker";

export class WorkerSync {
  constructor(pool) {
    this.pool = pool;
    this.lanes = new Map(WORKER_DOMAINS.map((domain) => [domain, { running: null, queued: false, left: [] }]));
  }

  async request(domains = WORKER_DOMAINS) {
    await Promise.all(domains.map((domain) => this.requestDomain(domain)));
    const running = () => domains.map((domain) => this.lanes.get(domain).running).filter(Boolean);
    while (running().length > 0) await Promise.all(running());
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
    if (pool.isManaged(plugin)) void this.requestDomain(pool.domainOfEntry(plugin));
  }

  async run(domain, lane) {
    const { pool } = this;
    await consolidateExcessDomainSlots(pool, domain, pool.hostServiceNames(), pool.hostSeamNames());
    const active = new Set(pool.activeIds());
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
        void this.request();
        continue;
      }
      slot.assigned.add(plugin);
      pool.pluginToSlot.set(plugin, slot.id);
    }
    await Promise.all(this.assign(domain, lane));
    pool.changed();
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
      const plugins = specs.map(({ id, entrySpec }) => ({ id, index: pool.indexOf(id), entrySpec, snapshot: pool.lifecycle?.takeRawSnapshot?.(id) ?? null }));
      updates.push(slot.call("worker.assign", { plugins, remoteServices, remoteSeams }).catch(() => null));
    }
    return updates;
  }
}
