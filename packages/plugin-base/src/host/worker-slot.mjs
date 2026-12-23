import { Worker } from "node:worker_threads";
import { ownsService, serviceScope } from "@fuyu/plugin-manifest/names";
import { defineService } from "../services.mjs";
import { serviceError } from "./services.mjs";
import { SOURCE } from "./sources.mjs";

export const WORKER_CHILD_URL = new URL("./worker-child.mjs", import.meta.url);

const PLUGIN_FIELD_RPCS = new Set([
  "pluginKernel.activityPut",
  "pluginKernel.activityRemove",
  "pluginKernel.activityList",
  "pluginKernel.activityClear",
  "pluginKernel.trayCardSet",
  "pluginKernel.trayCardClear",
  "settings.openPlugin",
]);

const listOf = (value) => (Array.isArray(value) ? value.filter((item) => typeof item === "string") : []);

function hasDeclaredPermission(entry, permission) {
  const options = entry?.options;
  const declared = listOf(options?.[SOURCE]?.declared?.permissions ?? options?.permissions);
  return declared.includes(permission);
}

export function verifyRpcOwnership(method, params, allowedPlugins, entryOfId = null) {
  if (typeof method !== "string" || !allowedPlugins) return false;
  if (PLUGIN_FIELD_RPCS.has(method)) {
    return typeof params?.plugin === "string" && allowedPlugins.has(params.plugin);
  }
  if (method === "pluginKernel.windowOpen") {
    const plugin = params?.spec?.pluginId;
    if (typeof plugin !== "string" || !allowedPlugins.has(plugin)) return false;
    if (params?.spec?.aboveFullscreen === true && (!entryOfId || !hasDeclaredPermission(entryOfId(plugin), "windows:above-fullscreen"))) {
      return false;
    }
    return true;
  }
  if (method === "pluginKernel.windowClaim") {
    return typeof params?.pluginId === "string" && allowedPlugins.has(params.pluginId);
  }
  if (method === "pluginKernel.windowControl") {
    const plugin = params?.pluginId;
    if (typeof plugin !== "string" || !allowedPlugins.has(plugin)) return false;
    if (params?.aboveFullscreen === true && (!entryOfId || !hasDeclaredPermission(entryOfId(plugin), "windows:above-fullscreen"))) {
      return false;
    }
    return true;
  }
  return false;
}

export function mountRemoteProvider({ providers, serviceHub, entry, plugin, defSpec, invokeRemote, onInterest }) {
  const def = defineService(defSpec.name, { methods: defSpec.methods ?? {}, events: defSpec.events ?? {} });
  if (!entry) return null;
  const declaredReplaces = [...listOf(entry.options?.replaces), ...listOf(entry.options?.[SOURCE]?.declared?.replaces)];
  const hostReplacing = declaredReplaces.includes(def.name);
  if (!ownsService(plugin, def.name) && !hostReplacing) {
    const scope = serviceScope(plugin);
    const rule = scope ? `its services are named ${scope}.<name>/v1` : "only a plugin named @scope/name can provide services";
    throw serviceError("service-scope", `${plugin} cannot provide ${def.name}: ${rule}; to replace a built-in service, list it in fuyu.replaces`, {
      plugin,
      service: def.name,
    });
  }
  const active = serviceHub?.providers?.get?.(def.name);
  if (active && active.kind === "third-party" && active.plugin !== plugin && !hostReplacing) {
    throw serviceError("forbidden", `${plugin} cannot overwrite service ${def.name} owned by ${active.plugin}`, {
      plugin,
      service: def.name,
    });
  }
  const existing = providers.get(def.name);
  if (existing?.plugin === plugin) {
    providers.delete(def.name);
    void existing.handle.dispose();
  }
  const impl = Object.fromEntries(
    Object.keys(def.methods).map((m) => [
      m,
      (params, caller) => invokeRemote(def.name, m, params, { plugin: caller?.plugin ?? null, window: caller?.window ?? null }, caller?.progress ?? null),
    ]),
  );
  const handle = serviceHub.provideProxy({ entry, plugin, replacing: hostReplacing, definition: def, impl });
  if (onInterest) handle.onInterest((events) => onInterest(def.name, events));
  const record = { plugin, handle };
  providers.set(def.name, record);
  return record;
}

export function emitRemoteService(providers, plugin, params) {
  const rec = providers.get(params?.service);
  if (rec?.plugin === plugin) {
    rec.handle.emit(params.event, params.data, params.targetPlugin ?? undefined);
  }
}

export function publishSubHostWindowEvent({ extensions, allowedPlugins, params, settleIsland }) {
  const targetPlugin = params?.data?.plugin;
  if (typeof targetPlugin !== "string" || !allowedPlugins?.has(targetPlugin)) return;
  if (params.name === "island.request") {
    const action = params.data?.action;
    if (action !== "open" && action !== "openBuiltin") return;
    const subId = params.data?.id;
    const island = Array.isArray(extensions) ? extensions.find((ext) => typeof ext?.request === "function" && typeof ext?.settle === "function") : null;
    if (!island) {
      settleIsland?.({ id: subId, error: { code: "not-ready", message: "the island window is not connected" } });
      return;
    }
    island.request(action, targetPlugin, params.data?.page).then(
      (value) => settleIsland?.({ id: subId, value: value ?? true }),
      (err) => settleIsland?.({ id: subId, error: { code: err?.code ?? "failed", message: String(err?.message ?? err) } }),
    );
  }
}

export function mergeReportedStatus(status, reported, tier) {
  const net = [...new Set([...(status.undeclared?.network ?? []), ...(reported.undeclared?.network ?? [])])];
  const undeclared = status.undeclared || reported.undeclared ? { ...status.undeclared, ...reported.undeclared, ...(net.length ? { network: net } : {}) } : undefined;
  const setup = reported.setup ?? status.setup;
  const requires = status.requires ?? reported.requires;
  const enhances = status.enhances ?? reported.enhances;
  return {
    ...reported,
    tier,
    kind: status.kind,
    source: status.source,
    ...(setup ? { setup } : {}),
    ...(undeclared ? { undeclared } : {}),
    ...(requires ? { requires } : {}),
    ...(enhances ? { enhances } : {}),
  };
}

export function unmountRemoteProviders(providers, plugin, serviceName = null) {
  for (const [name, rec] of [...providers.entries()]) {
    if (rec.plugin === plugin && (!serviceName || name === serviceName)) {
      providers.delete(name);
      void rec.handle.dispose();
    }
  }
}

export function isWorkerSlotSaturated(slot, { maxPluginsPerWorker, maxOldGenerationSizeMb, maxSlotHeapRatio, maxSlotCpuRatio, maxSlotLagMs, now = Date.now() }) {
  if (slot.assigned.size >= maxPluginsPerWorker) return true;
  const heapCap = maxOldGenerationSizeMb * 1048576 * maxSlotHeapRatio;
  if (slot.heapUsedBytes >= heapCap) return true;
  if (slot.lastAssignAt && now - slot.lastAssignAt < 1_500) return false;
  if ((slot.cpuRatio ?? 0) >= maxSlotCpuRatio) return true;
  if (Atomics.load(slot.sharedView, 2) >= maxSlotLagMs) return true;
  return false;
}

export function selectHealthyWorkerSlot(slots, quarantined, limits, domain = null) {
  let bestOpen = null;
  let lightest = null;
  let healthyCount = 0;
  for (const slot of slots) {
    if (domain && (slot.domain ?? "third-party") !== domain) continue;
    if ([...slot.assigned].some((p) => quarantined.has(p))) continue;
    healthyCount += 1;
    const lighter =
      !lightest ||
      slot.assigned.size < lightest.assigned.size ||
      (slot.assigned.size === lightest.assigned.size && slot.heapUsedBytes < lightest.heapUsedBytes);
    if (lighter) lightest = slot;
    if (!isWorkerSlotSaturated(slot, limits)) {
      if (!bestOpen || slot.assigned.size > bestOpen.assigned.size) bestOpen = slot;
    }
  }
  return { bestOpen, lightest, healthyCount };
}

export async function pickOrSpawnDomainSlot(pool, plugin) {
  if (pool.stopped) return null;
  const domain = pool.domainOfEntry(plugin);
  const maxForDomain = domain === "official" ? pool.maxOfficialWorkers : pool.maxWorkers;
  const maxExtra = domain === "official" ? (pool.maxOfficialQuarantineWorkers ?? 1) : (pool.maxQuarantineWorkers ?? 2);
  const limits = pool.slotSaturationLimits(domain);
  const split = domain === "official" ? [...pool.quarantined].find((id) => pool.domainOfEntry(id) === domain && pool.quarantined.bucketOf(id) !== null) : undefined;
  if (split !== undefined && !pool.quarantined.has(plugin)) pool.quarantined.join(plugin, 1, split);
  if (!pool.quarantined.has(plugin)) {
    const { bestOpen, lightest, healthyCount } = selectHealthyWorkerSlot(pool.slots.values(), pool.quarantined, limits, domain);
    if (bestOpen) return bestOpen;
    if (healthyCount < maxForDomain) return pool.spawnSlot(domain);
    if (lightest) return lightest;
  }
  const bucket = typeof pool.quarantined.bucketOf === "function" ? pool.quarantined.bucketOf(plugin) : null;
  if (bucket !== null) {
    for (const slot of pool.slots.values()) {
      if (slot.domain !== domain || slot.assigned.size === 0) continue;
      const full = domain === "official" ? slot.assigned.size >= limits.maxPluginsPerWorker : isWorkerSlotSaturated(slot, limits);
      if (!full && [...slot.assigned].every((id) => pool.quarantined.bucketOf(id) === bucket)) {
        return slot;
      }
    }
  }
  const domainQuarantined = [...pool.quarantined].filter((id) => pool.domainOfEntry(id) === domain).length;
  const hardCap = maxForDomain + Math.min(domainQuarantined, maxExtra);
  if (pool.workerCount(domain) < hardCap) return pool.spawnSlot(domain);
  let fallback = null;
  for (const slot of pool.slots.values()) {
    if (slot.domain !== domain) continue;
    if (!fallback || slot.assigned.size < fallback.assigned.size) fallback = slot;
  }
  return fallback ?? pool.spawnSlot(domain);
}

export function askWorkerToStop(worker, waitMs) {
  return new Promise((resolve) => {
    const timer = setTimeout(resolve, waitMs);
    worker.once("exit", () => (clearTimeout(timer), resolve()));
    worker.postMessage({ type: "call", id: 0, method: "stop", params: null });
  });
}

const WORKER_SAFE_FLAGS = /^--(?:(?:no-)?experimental-(?:strip|transform)-types|enable-source-maps|disable-sigusr1)$/;

export function workerExecArgv(execArgv = process.execArgv) {
  return execArgv.filter((arg) => WORKER_SAFE_FLAGS.test(arg));
}

export async function createWorkerSlot({ id, domain = "third-party", workerData, resourceLimits, timeoutMs, onNotify, onCall, onCrash, onSpawn = null }) {
  const sharedBuffer = new SharedArrayBuffer(64);
  const sharedView = new Int32Array(sharedBuffer);
  const worker = new Worker(WORKER_CHILD_URL, {
    execArgv: workerExecArgv(),
    workerData: { ...workerData, sharedBuffer },
    resourceLimits,
  });
  onSpawn?.(worker);
  const pending = new Map();
  let nextCall = 0;
  let ready = false;
  let readyResolve;
  let readyReject;
  const readyPromise = new Promise((res, rej) => {
    readyResolve = res;
    readyReject = rej;
  });

  const slot = {
    id,
    domain,
    worker,
    sharedView,
    get heapUsedBytes() {
      return Atomics.load(sharedView, 3) * 1024;
    },
    assigned: new Set(),
    assignedKey: "",
    round: 0,
    builds: new Map(),
    replacing: new Map(),
    pending,
    stall: null,
    probing: false,
    lastError: null,
    terminated: false,
    call(method, params, onProgress = null, waitMs = timeoutMs) {
      if (slot.terminated) return Promise.reject(serviceError("peer-gone", "the plugin worker terminated"));
      const callId = ++nextCall;
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
          pending.delete(callId);
          reject(serviceError("timeout", `worker did not answer ${method} within ${waitMs} ms`, { method }));
        }, waitMs);
        timer.unref?.();
        pending.set(callId, {
          resolve: (v) => (clearTimeout(timer), resolve(v)),
          reject: (e) => (clearTimeout(timer), reject(e)),
          onProgress,
        });
        worker.postMessage({ type: "call", id: callId, method, params });
      });
    },
    notify(method, params) {
      if (!slot.terminated) worker.postMessage({ type: "notify", method, params });
    },
    reply(callId, result, error = null) {
      if (slot.terminated) return;
      worker.postMessage(
        error
          ? {
              type: "result",
              id: callId,
              error: {
                code: error?.code ?? "failed",
                message: String(error?.message ?? error),
                ...(error?.data === undefined ? {} : { data: error.data }),
              },
            }
          : { type: "result", id: callId, result: result === undefined ? null : result },
      );
    },
    progress(callId, chunk) {
      if (!slot.terminated) worker.postMessage({ type: "progress", id: callId, data: chunk ?? null });
    },
  };

  worker.on("message", (msg) => {
    if (slot.terminated || !msg || typeof msg !== "object") return;
    if (msg.type === "notify" && msg.method === "worker.ready") {
      ready = true;
      readyResolve(slot);
      return;
    }
    if (msg.type === "result") {
      const call = pending.get(msg.id);
      if (!call) return;
      pending.delete(msg.id);
      if (msg.error) call.reject(Object.assign(new Error(msg.error.message ?? "failed"), { code: msg.error.code ?? "failed", data: msg.error.data }));
      else call.resolve(msg.result);
      return;
    }
    if (msg.type === "progress") {
      pending.get(msg.id)?.onProgress?.(msg.data);
      return;
    }
    if (msg.type === "notify") {
      onNotify(slot, msg.method, msg.params);
      return;
    }
    if (msg.type === "call") void onCall(slot, msg);
  });

  worker.on("error", (err) => {
    slot.lastError = err;
    readyReject(err);
  });

  worker.on("exit", (code) => {
    if (!ready) return readyReject(slot.lastError ?? new Error(`worker exited before it was ready (code ${code})`));
    if (slot.terminated) return;
    const err = slot.lastError;
    const isOom = err?.code === "ERR_WORKER_OUT_OF_MEMORY" || /out of memory|JS heap out of memory/i.test(String(err?.message ?? ""));
    onCrash(slot, isOom ? "oom" : "crash", err?.message ?? `worker exited with code ${code}`);
  });

  await readyPromise;
  return slot;
}
