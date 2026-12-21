import { subscriberId } from "./service-interest.mjs";
import { serviceError } from "./services.mjs";
import { SOURCE } from "./sources-key.mjs";
import { Departures } from "./tier-moves.mjs";
import { serializeWorkerEntry, workerDomainOf } from "./tiers.mjs";
import {
  WORKER_CHILD_URL, createWorkerSlot, emitRemoteService, isWorkerSlotSaturated, mergeReportedStatus, mountRemoteProvider,
  pickOrSpawnDomainSlot, publishSubHostWindowEvent, unmountRemoteProviders, verifyRpcOwnership,
} from "./worker-slot.mjs";
import { BlockedStrikes, WorkerStall, probeStall } from "./worker-stall.mjs";

export { WORKER_CHILD_URL };
export const WORKER_WINDOW = "worker";
export const WORKER_REASON = "runs in the third-party worker fault pool";
export const OFFICIAL_WORKER_REASON = "runs in the shared official worker domain";
export const DEFAULT_WORKER_POOL_MAX = 4;
export const DEFAULT_WORKER_MAX_PLUGINS = 8;
export const DEFAULT_OFFICIAL_WORKER_MAX = 1;
export const DEFAULT_OFFICIAL_WORKER_MAX_PLUGINS = 64;
export const DEFAULT_OFFICIAL_WORKER_OLD_SPACE_MB = 64;
export const DEFAULT_WORKER_LOAD_HEAP_RATIO = 0.6;
export const DEFAULT_WORKER_LOAD_CPU_RATIO = 0.5;
export const DEFAULT_WORKER_LOAD_LAG_MS = 150;
export const DEFAULT_WORKER_OLD_SPACE_MB = 48;
export const DEFAULT_WORKER_YOUNG_SPACE_MB = 4;
export const DEFAULT_WORKER_STACK_MB = 1;
export const DEFAULT_WORKER_HEARTBEAT_MS = 250;
export const DEFAULT_WORKER_HANG_MS = 4_500;

export class WorkerPoolHub {
  constructor(opts) {
    const {
      dir, config = "plugins.yml", dataDir = null, appVersion = null, locale = "zh-CN", apiNames = [], dev = false,
      maxWorkers = DEFAULT_WORKER_POOL_MAX, maxPluginsPerWorker = DEFAULT_WORKER_MAX_PLUGINS,
      maxOfficialWorkers = DEFAULT_OFFICIAL_WORKER_MAX, maxPluginsPerOfficialWorker = DEFAULT_OFFICIAL_WORKER_MAX_PLUGINS,
      officialMaxOldGenerationSizeMb = DEFAULT_OFFICIAL_WORKER_OLD_SPACE_MB,
      maxSlotHeapRatio = DEFAULT_WORKER_LOAD_HEAP_RATIO, maxSlotCpuRatio = DEFAULT_WORKER_LOAD_CPU_RATIO,
      maxSlotLagMs = DEFAULT_WORKER_LOAD_LAG_MS, maxOldGenerationSizeMb = DEFAULT_WORKER_OLD_SPACE_MB,
      maxYoungGenerationSizeMb = DEFAULT_WORKER_YOUNG_SPACE_MB, stackSizeMb = DEFAULT_WORKER_STACK_MB,
      heartbeatMs = DEFAULT_WORKER_HEARTBEAT_MS, hangTimeoutMs = DEFAULT_WORKER_HANG_MS, timeoutMs = 30_000, faultNotifier = null,
    } = opts;
    Object.assign(this, {
      dir, config, dataDir, appVersion, locale, apiNames, dev,
      maxWorkers: Math.max(1, maxWorkers), maxPluginsPerWorker: Math.max(1, maxPluginsPerWorker),
      maxOfficialWorkers: Math.max(1, maxOfficialWorkers), maxPluginsPerOfficialWorker: Math.max(1, maxPluginsPerOfficialWorker),
      maxSlotHeapRatio, maxSlotCpuRatio, maxSlotLagMs,
      resourceLimits: { maxOldGenerationSizeMb, maxYoungGenerationSizeMb, stackSizeMb },
      officialResourceLimits: { maxOldGenerationSizeMb: officialMaxOldGenerationSizeMb, maxYoungGenerationSizeMb, stackSizeMb },
      heartbeatMs, hangTimeoutMs, timeoutMs, faultNotifier,
      slots: new Map(), nextSlotId: 0, pluginToSlot: new Map(), pluginIndices: new Map(), indexToPlugin: new Map(), nextPluginIndex: 0,
      quarantined: new Set(), strikes: new BlockedStrikes(), statuses: new Map(), timersByPlugin: new Map(), remoteProviders: new Map(), watchers: new Set(),
      activeIds: () => [], entryOfId: () => null, gate: null, moves: null, serviceHub: null, netGateway: null, lifecycle: null,
      departures: new Departures((id) => void (this.stopped || this.moves?.arrived(id))), left: [],
      logs: null, onClientMessage: null, extensions: null, rpc: null, powerPolicy: null,
      offServicesWatch: null, offSeamsWatch: null, syncing: null, syncQueued: false, stopped: false, watchdog: null,
    });
  }

  armWatchdog() { if (!this.stopped) this.watchdog ??= setInterval(() => this.checkHeartbeats(), this.heartbeatMs).unref(); }
  disarmWatchdog() { clearInterval(this.watchdog); this.watchdog = null; }

  attach(deps) {
    this.offServicesWatch?.(); this.offSeamsWatch?.();
    Object.assign(this, deps);
    this.offServicesWatch = this.serviceHub?.watch?.(() => this.broadcastServices()) ?? null;
    const extHub = Array.isArray(this.extensions) ? this.extensions.find((ext) => typeof ext?.watchSeams === "function") : null;
    this.offSeamsWatch = extHub?.watchSeams?.(() => this.broadcastSeams()) ?? null;
  }

  hostServiceNames() {
    return this.serviceHub ? [...new Set([...(this.serviceHub.builtins?.keys() ?? []), ...(this.serviceHub.providers?.keys() ?? [])])] : [];
  }

  hostSeamNames() {
    const extHub = Array.isArray(this.extensions) ? this.extensions.find((ext) => typeof ext?.activeBuiltinSeams === "function") : null;
    return extHub ? extHub.activeBuiltinSeams() : [];
  }

  broadcastServices() {
    if (this.stopped || this.slots.size === 0) return;
    const services = this.hostServiceNames();
    for (const slot of this.slots.values()) slot.notify("worker.services", { services });
  }

  broadcastSeams() {
    if (this.stopped || this.slots.size === 0) return;
    const seams = this.hostSeamNames();
    for (const slot of this.slots.values()) slot.notify("worker.seamsAvailable", { seams });
  }

  indexOf(plugin) {
    let idx = this.pluginIndices.get(plugin);
    if (!idx) {
      idx = ++this.nextPluginIndex;
      this.pluginIndices.set(plugin, idx);
      this.indexToPlugin.set(idx, plugin);
    }
    return idx;
  }

  domainOfEntry(plugin) { return workerDomainOf(this.entryOfId(plugin)?.options); }
  domainOfPlugin(plugin) { return this.slots.get(this.pluginToSlot.get(plugin))?.domain ?? null; }
  workerCount(domain = null) {
    if (!domain) return this.slots.size;
    let count = 0;
    for (const slot of this.slots.values()) if (slot.domain === domain) count += 1;
    return count;
  }

  watch(listener) { this.watchers.add(listener); return () => this.watchers.delete(listener); }
  changed() { for (const listener of this.watchers) listener(); }
  isManaged(plugin) { return typeof plugin === "string" && this.activeIds().includes(plugin); }
  statusOf(id) { return this.statuses.get(id) ?? null; }
  running(id) { return this.statusOf(id)?.state === "running"; }
  holds(id) { return this.pluginToSlot.has(id) || this.departures.has(id); }
  timers() { return Object.fromEntries(this.timersByPlugin.entries()); }
  subscribers() { return [...this.pluginToSlot.keys()].map((id) => subscriberId(WORKER_WINDOW, id)); }

  forwardWindowPublish(name, data, options) {
    if (name !== "service" || options?.privilegedOnly || options?.peer) return;
    if (options?.plugin) {
      const slotId = this.pluginToSlot.get(options.plugin);
      if (slotId) this.slots.get(slotId)?.notify("service", { ...data, plugin: options.plugin });
      return;
    }
    for (const slot of this.slots.values()) slot.notify("service", data);
  }

  merge(statuses) {
    return statuses.map((status) => {
      if (status.blocked?.by !== "tier" || status.blocked?.tier !== "worker") return status;
      const reported = this.statusOf(status.id);
      if (reported) return mergeReportedStatus(status, reported, "worker");
      const reason = this.domainOfEntry(status.id) === "official" ? OFFICIAL_WORKER_REASON : WORKER_REASON;
      return { ...status, state: "loading", tier: "worker", reason };
    });
  }

  requestSync() {
    if (this.stopped) return Promise.resolve();
    if (this.syncing) return ((this.syncQueued = true), this.syncing);
    this.syncing = this.runSync().finally(() => {
      this.syncing = null;
      for (const gone of this.left.splice(0)) gone();
      if (this.syncQueued && !this.stopped) { this.syncQueued = false; void this.requestSync(); }
    });
    return this.syncing;
  }

  async runSync() {
    const wanted = new Set(this.activeIds());
    for (const [plugin, slotId] of [...this.pluginToSlot.entries()]) {
      const slot = this.slots.get(slotId);
      if (!wanted.has(plugin) || (slot && slot.domain !== this.domainOfEntry(plugin))) {
        this.left.push(this.departures.begin(plugin));
        this.pluginToSlot.delete(plugin); this.statuses.delete(plugin); this.timersByPlugin.delete(plugin);
        this.dropProvidersForPlugin(plugin);
        this.serviceHub?.dropSubscriber?.(subscriberId(WORKER_WINDOW, plugin));
        this.serviceHub?.root?.emit?.("plugin-base/remote-plugin-gone", plugin);
        slot?.assigned.delete(plugin);
      }
    }
    for (const plugin of wanted) {
      if (this.pluginToSlot.has(plugin)) continue;
      const slot = await this.pickOrCreateSlot(plugin);
      if (!slot) continue;
      slot.assigned.add(plugin);
      this.pluginToSlot.set(plugin, slot.id);
    }
    const updates = [];
    const remoteServices = this.hostServiceNames();
    const remoteSeams = this.hostSeamNames();
    const seamsKey = JSON.stringify(remoteSeams);
    for (const [slotId, slot] of [...this.slots.entries()]) {
      if (slot.assigned.size === 0) {
        updates.push(
          (slot.assignedKey ? slot.call("worker.assign", { plugins: [], remoteServices, remoteSeams }).catch(() => null) : Promise.resolve())
            .then(() => this.terminateSlot(slotId)),
        );
        continue;
      }
      const ids = [...slot.assigned].sort();
      const specs = ids.map((id) => ({ id, entrySpec: serializeWorkerEntry(this.entryOfId(id)) }));
      const key = `${seamsKey}|${JSON.stringify(specs.map(({ id, entrySpec }) => [id, entrySpec?.options?.name ?? "", entrySpec?.sourceMeta?.version ?? "", entrySpec?.options?.config ?? null]))}`;
      if (key !== slot.assignedKey) {
        slot.assignedKey = key;
        slot.lastAssignAt = Date.now();
        const payload = specs.map(({ id, entrySpec }) => ({ id, index: this.indexOf(id), entrySpec, snapshot: this.lifecycle?.takeRawSnapshot?.(id) ?? null }));
        updates.push(slot.call("worker.assign", { plugins: payload, remoteServices, remoteSeams }).catch(() => null));
      }
    }
    await Promise.all(updates);
    this.changed();
  }

  slotSaturationLimits(domain = "third-party") {
    const official = domain === "official";
    return {
      maxPluginsPerWorker: official ? this.maxPluginsPerOfficialWorker : this.maxPluginsPerWorker,
      maxOldGenerationSizeMb: (official ? this.officialResourceLimits : this.resourceLimits).maxOldGenerationSizeMb,
      maxSlotHeapRatio: this.maxSlotHeapRatio, maxSlotCpuRatio: this.maxSlotCpuRatio, maxSlotLagMs: this.maxSlotLagMs,
    };
  }

  isSlotSaturated(slot) { return isWorkerSlotSaturated(slot, this.slotSaturationLimits(slot?.domain ?? "third-party")); }
  pickOrCreateSlot(plugin) { return pickOrSpawnDomainSlot(this, plugin); }

  async spawnSlot(domain = "third-party") {
    const id = ++this.nextSlotId;
    const slot = await createWorkerSlot({
      id, domain,
      workerData: {
        dir: this.dir, config: this.config, dataDir: this.dataDir,
        appVersion: this.appVersion, locale: this.locale, apiNames: this.apiNames,
        dev: this.dev, heartbeatMs: this.heartbeatMs,
      },
      resourceLimits: domain === "official" ? this.officialResourceLimits : this.resourceLimits,
      timeoutMs: this.timeoutMs,
      onNotify: (s, method, params) => this.handleWorkerNotify(s, method, params),
      onCall: (s, msg) => this.handleWorkerCall(s, msg),
      onCrash: (s, kind, detail) => { if (!this.stopped) this.handleSlotCrash(s, kind, detail); },
    });
    if (this.stopped) { slot.terminated = true; await slot.worker.terminate(); return null; }
    slot.stall = new WorkerStall({ heartbeatMs: this.heartbeatMs, hangTimeoutMs: this.hangTimeoutMs });
    slot.stall.reset(performance.now(), Atomics.load(slot.sharedView, 0));
    this.slots.set(id, slot); this.armWatchdog();
    if (this.powerPolicy) void slot.call("power", this.powerPolicy).catch(() => null);
    return slot;
  }

  handleWorkerNotify(slot, method, params) {
    if (method === "worker.state") {
      if (typeof params?.load?.cpuRatio === "number") slot.cpuRatio = params.load.cpuRatio;
      for (const st of Array.isArray(params?.plugins) ? params.plugins : []) {
        if (!slot.assigned.has(st?.id)) continue;
        const prev = this.statuses.get(st.id)?.state;
        this.statuses.set(st.id, { ...st, tier: "worker" });
        if (prev === "running" && st.state !== "running") this.serviceHub?.root?.emit?.("plugin-base/remote-plugin-gone", st.id);
      }
      for (const plugin of slot.assigned) this.timersByPlugin.delete(plugin);
      for (const [plugin, count] of Object.entries(params?.timers ?? {})) {
        if (slot.assigned.has(plugin) && count > 0) this.timersByPlugin.set(plugin, count);
      }
      this.changed();
    } else if (method === "worker.log" && params) this.logs?.push(params);
    else if (method === "worker.fault" && slot.assigned.has(params?.plugin)) this.gate?.fault(params.plugin, new Error(params.message ?? "worker fault"));
    else if (method === "clients.publish" && slot.assigned.has(params?.plugin)) this.onClientMessage?.(params);
    else if (method === "window.publish") {
      publishSubHostWindowEvent({
        extensions: this.extensions, allowedPlugins: slot.assigned, params,
        settleIsland: (res) => void slot.call("window.call", { method: "island.result", params: res, window: "island", plugin: null }).catch(() => null),
      });
    } else if (method === "worker.emitService" && slot.assigned.has(params?.plugin)) {
      emitRemoteService(this.remoteProviders, params.plugin, params);
    }
  }

  async handleWorkerCall(slot, msg) {
    try {
      const { method, params } = msg;
      if (method === "net.fetch") {
        if (!slot.assigned.has(params?.plugin)) throw serviceError("forbidden", "unassigned plugin network request");
        if (!this.netGateway) throw serviceError("network-gateway-unavailable", "network gateway is not available");
        return slot.reply(msg.id, await this.netGateway.serializeExecute(params));
      }
      if (method === "service.call") {
        if (!slot.assigned.has(params?.plugin)) throw serviceError("forbidden", `worker cannot call service as ${params?.plugin}`);
        this.serviceHub?.allowed?.({ plugin: params.plugin }, params.service);
        return slot.reply(msg.id, await this.serviceHub.invoke(params.service, params.method, params.params, { plugin: params.plugin }, { timeoutMs: params.timeoutMs, onProgress: (chunk) => slot.progress(msg.id, chunk) }));
      }
      if (method === "service.on" || method === "service.off") {
        if (!slot.assigned.has(params?.plugin)) throw serviceError("forbidden", `worker cannot subscribe as ${params?.plugin}`);
        return slot.reply(msg.id, this.serviceHub.windowCall(method, params, WORKER_WINDOW, params.plugin));
      }
      if (method === "worker.provide") {
        if (!slot.assigned.has(params?.plugin)) throw serviceError("forbidden", "unassigned plugin cannot provide service");
        this.registerRemoteProvider(slot, params.plugin, params.definition, Boolean(params.replacing));
        return slot.reply(msg.id, true);
      }
      if (method === "worker.unprovide") {
        if (slot.assigned.has(params?.plugin)) this.unregisterRemoteProvider(params.plugin, params.service);
        return slot.reply(msg.id, true);
      }
      if (method === "rpc.call") {
        if (!this.rpc || !verifyRpcOwnership(params?.method, params?.params, slot.assigned, this.entryOfId)) {
          throw serviceError("forbidden", `worker cannot call Rust ${params?.method}`);
        }
        return slot.reply(msg.id, await this.rpc.call(params.method, params.params));
      }
      throw serviceError("no-method", `WorkerPoolHub has no method ${method}`);
    } catch (error) {
      slot.reply(msg.id, null, error);
    }
  }

  registerRemoteProvider(slot, plugin, defSpec, replacing) {
    mountRemoteProvider({
      providers: this.remoteProviders, serviceHub: this.serviceHub, entry: this.entryOfId(plugin), plugin, defSpec, replacing,
      invokeRemote: (service, method, params, caller, progress) => slot.call("service.invoke", { service, method, params, caller }, progress),
      onInterest: (service, events) => slot.notify("worker.interest", { service, events }),
    });
  }

  unregisterRemoteProvider(plugin, serviceName) { unmountRemoteProviders(this.remoteProviders, plugin, serviceName); }
  dropProvidersForPlugin(plugin) { unmountRemoteProviders(this.remoteProviders, plugin); }

  checkHeartbeats() {
    if (this.stopped) return;
    const now = performance.now();
    for (const slot of [...this.slots.values()]) {
      if (slot.terminated) continue;
      const beat = Atomics.load(slot.sharedView, 0);
      if (slot.assigned.size === 0) { slot.stall.reset(now, beat); continue; }
      const verdict = slot.stall.check(now, beat);
      if (!verdict) { probeStall(slot); continue; }
      const { silentMs, burnedMs } = slot.stall;
      this.handleSlotCrash(slot, verdict === "spin" ? "hang" : "blocked", `worker event loop did not respond for ${Math.round(silentMs)} ms and used ${Math.round(burnedMs)} ms of CPU`);
    }
  }

  handleSlotCrash(slot, kind, detail) {
    if (slot.terminated) return;
    const activeCandidate = this.indexToPlugin.get(Atomics.load(slot.sharedView, 1)) ?? null;
    const assigned = [...slot.assigned];
    let culprit = activeCandidate && slot.assigned.has(activeCandidate) ? activeCandidate : null;
    if (!culprit && assigned.length === 1) culprit = assigned[0];
    const quotaMb = (slot.domain === "official" ? this.officialResourceLimits : this.resourceLimits).maxOldGenerationSizeMb;
    void this.terminateSlot(slot.id);
    if (culprit && kind === "blocked" && !this.strikes.add(culprit)) {
      this.quarantined.add(culprit);
      this.logs?.push({ at: Date.now(), type: "warn", name: culprit, plugin: culprit, text: `${detail}; it starts again in a worker of its own` });
    } else if (culprit) {
      this.strikes.forget(culprit); this.quarantined.delete(culprit);
      this.disableCulprit(culprit, kind === "blocked" ? "hang" : kind, detail, quotaMb);
    } else {
      for (const survivor of assigned) this.quarantined.add(survivor);
    }
    void this.requestSync();
  }

  disableCulprit(pluginId, kind, detail, quotaMb = this.resourceLimits.maxOldGenerationSizeMb) {
    const reason =
      kind === "hang"
        ? `worker thread stopped responding (${detail}); paused until Fuyu restarts`
        : kind === "oom"
          ? `worker thread exceeded its heap quota (${quotaMb} MB); paused until Fuyu restarts`
          : `worker thread exited unexpectedly (${detail}); paused until Fuyu restarts`;
    this.gate?.block(pluginId, { state: "auto-disabled", at: Date.now(), blocked: { by: kind, quotaMb, hangMs: this.hangTimeoutMs }, reason });
    const displayName = this.entryOfId(pluginId)?.options?.[SOURCE]?.displayName ?? null;
    void this.faultNotifier?.notify({ pluginId, displayName, kind });
  }

  async terminateSlot(slotId) {
    const slot = this.slots.get(slotId);
    if (!slot || slot.terminated) return;
    slot.terminated = true;
    this.slots.delete(slotId); if (this.slots.size === 0) this.disarmWatchdog();
    const left = [...slot.assigned].map((plugin) => this.departures.begin(plugin));
    for (const plugin of slot.assigned) {
      if (this.pluginToSlot.get(plugin) === slotId) this.pluginToSlot.delete(plugin);
      this.statuses.delete(plugin); this.timersByPlugin.delete(plugin);
      this.dropProvidersForPlugin(plugin);
      this.serviceHub?.dropSubscriber?.(subscriberId(WORKER_WINDOW, plugin));
      this.serviceHub?.root?.emit?.("plugin-base/remote-plugin-gone", plugin);
    }
    for (const call of slot.pending.values()) call.reject(serviceError("peer-gone", "the plugin worker stopped"));
    slot.pending.clear();
    await slot.worker.terminate().catch(() => null);
    for (const gone of left) gone();
  }

  forPlugin(kind, plugin, payload) {
    const slotId = this.pluginToSlot.get(plugin);
    const slot = slotId ? this.slots.get(slotId) : null;
    if (!slot) return this.isManaged(plugin) ? Promise.reject(serviceError("not-ready", `worker for ${plugin} is not ready`, { kind, plugin })) : null;
    return slot.call(kind, { plugin, ...payload });
  }

  setLocale(locale) { this.locale = locale; for (const slot of this.slots.values()) void slot.call("locale", { locale }).catch(() => null); }
  setPowerPolicy(policy) { this.powerPolicy = policy; for (const slot of this.slots.values()) void slot.call("power", policy).catch(() => null); }

  async stop() {
    this.stopped = true;
    this.offServicesWatch?.(); this.offSeamsWatch?.();
    this.offServicesWatch = null; this.offSeamsWatch = null;
    this.disarmWatchdog();
    await Promise.all([...this.slots.keys()].map((id) => this.terminateSlot(id)));
  }
}
