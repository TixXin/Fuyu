import { lockdownWorkerChild } from "./worker-lockdown.mjs";
import { AsyncResource, createHook } from "node:async_hooks";
import { performance } from "node:perf_hooks";
import { getHeapStatistics } from "node:v8";
import { installRemoteSeams, invokeRemoteCallback } from "../app/host.mjs";
import { currentPlugin, setScopeHooks } from "./access.mjs";
import { blame } from "./blame.mjs";
import { answerDevRequest } from "./dev-listening.mjs";
import { forwardConsole } from "./dev-log.mjs";
import { startHost } from "./kernel.mjs";
import { installNetGuard, officialPlugin } from "./net-guard.mjs";
import { serviceError } from "./services.mjs";
import { disposed } from "./tier-moves.mjs";
import { hydrateWorkerEntries } from "./tiers.mjs";
import { WorkerRemoteLink } from "./worker-remote-link.mjs";

const { port, bootData, sharedSlot } = lockdownWorkerChild();
const pluginIndexMap = new Map();
const activeStack = [];
let retimeBeats = () => {};

function enterScope(id) {
  if (!sharedSlot) return;
  const idx = id ? (pluginIndexMap.get(id) ?? 0) : 0;
  activeStack.push(idx);
  Atomics.store(sharedSlot, 1, idx);
}

function leaveScope() {
  if (!sharedSlot) return;
  activeStack.pop();
  Atomics.store(sharedSlot, 1, activeStack.at(-1) ?? 0);
}

if (sharedSlot) {
  setScopeHooks(enterScope, leaveScope, { lock: true });
  const asyncEntered = new Set();
  createHook({
    before(asyncId) {
      const id = currentPlugin();
      if (id && pluginIndexMap.has(id)) {
        asyncEntered.add(asyncId);
        enterScope(id);
      }
    },
    after(asyncId) {
      if (asyncEntered.delete(asyncId)) leaveScope();
    },
    destroy(asyncId) {
      asyncEntered.delete(asyncId);
    },
  }).enable();
  let beatIntervalMs = bootData.heartbeatMs ?? 250;
  let lastBeatAt = performance.now();
  let lagStreak = 0;
  Atomics.store(sharedSlot, 0, 1);
  Atomics.store(sharedSlot, 2, 0);
  const shareHeap = () => Atomics.store(sharedSlot, 3, Math.round(getHeapStatistics().used_heap_size / 1024));
  shareHeap();
  const beat = () => {
    const now = performance.now();
    const lag = Math.max(0, Math.round(now - lastBeatAt - beatIntervalMs));
    lastBeatAt = now;
    lagStreak = lag >= 150 ? lagStreak + 1 : 0;
    Atomics.add(sharedSlot, 0, 1);
    shareHeap();
    Atomics.store(sharedSlot, 2, lagStreak >= 4 ? lag : 0);
  };
  let beating = setInterval(beat, beatIntervalMs).unref();
  retimeBeats = (ms) => {
    if (!(ms > 0) || ms === beatIntervalMs) return;
    clearInterval(beating);
    beatIntervalMs = ms;
    lastBeatAt = performance.now();
    beating = setInterval(beat, beatIntervalMs).unref();
  };
}

const pending = new Map();
let nextCallId = 0;

function callParent(method, params, onProgress = null) {
  const id = ++nextCallId;
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve: AsyncResource.bind(resolve), reject: AsyncResource.bind(reject), onProgress });
    port.postMessage({ type: "call", id, method, params });
  });
}

function notifyParent(method, params) {
  port.postMessage({ type: "notify", method, params });
}

const rpcHandlers = new Map();
const childRpc = {
  handle: (method, fn) => rpcHandlers.set(method, fn),
  call: (method, params, options) => callParent("rpc.call", { method, params: params ?? null }, options?.onProgress ?? null),
  notify: (method, params) => notifyParent("rpc.notify", { method, params: params ?? null }),
};

const assignedSet = new Set();
const devPlugins = new Set();
let offConsole = null;
let round = 0;
const localOwnedServices = new Set();
const remoteServiceTokens = new Map();
let lastRemoteServices = [];
let host = null;
let remoteSeams = null;
let unguardNet = null;
let lastCpuSample = process.cpuUsage();
let lastCpuAt = performance.now();
let lastCpuRatio = 0;

function dropRemoteServiceToken(name) {
  const unprovide = remoteServiceTokens.get(name);
  if (!unprovide) return;
  remoteServiceTokens.delete(name);
  try { unprovide(); } catch {}
}

const remoteLink = new WorkerRemoteLink({ callParent, notifyParent, dropRemoteServiceToken });

function syncRemoteServices(list) {
  if (Array.isArray(list)) lastRemoteServices = list;
  if (!host) return;
  const wanted = new Set(lastRemoteServices.filter((s) => typeof s === "string" && s && !localOwnedServices.has(s)));
  for (const name of [...remoteServiceTokens.keys()]) {
    if (!wanted.has(name) || host.serviceHub.providers.has(name)) dropRemoteServiceToken(name);
  }
  for (const name of wanted) {
    if (remoteServiceTokens.has(name) || host.serviceHub.providers.has(name)) continue;
    remoteServiceTokens.set(name, host.ctx.provide(name, Object.freeze({ service: name, remote: true })));
  }
}

async function settleFibers() {
  if (!host?.ctx?.registry) return;
  const tasks = [...host.ctx.registry.values()].flatMap((runtime) => [...runtime.fibers].map((fiber) => fiber.inertia).filter(Boolean));
  if (tasks.length > 0) await Promise.allSettled(tasks);
}

function sampleLoad() {
  const now = performance.now();
  const elapsedMs = now - lastCpuAt;
  if (elapsedMs >= 200) {
    const diff = process.cpuUsage(lastCpuSample);
    lastCpuSample = process.cpuUsage();
    lastCpuAt = now;
    lastCpuRatio = Math.min(2, (diff.user + diff.system) / 1000 / elapsedMs);
  }
  return { cpuRatio: Math.round(lastCpuRatio * 1000) / 1000 };
}

function reportState() {
  if (!host) return;
  notifyParent("worker.state", {
    round,
    plugins: host.status().filter((s) => assignedSet.has(s.id)),
    timers: host.timers(),
    load: sampleLoad(),
  });
}

async function handleParentRequest(method, params, sendProgress) {
  if (method === "worker.assign") {
    const entries = Array.isArray(params?.plugins) ? params.plugins : [];
    assignedSet.clear();
    devPlugins.clear();
    pluginIndexMap.clear();
    localOwnedServices.clear();
    for (const item of entries) {
      if (typeof item?.id === "string" && Number.isInteger(item?.index)) {
        pluginIndexMap.set(item.id, item.index);
        assignedSet.add(item.id);
        if (item.entrySpec?.options?.source === "dev") devPlugins.add(item.id);
      }
      const meta = item?.entrySpec?.sourceMeta;
      const owned = [
        ...(Array.isArray(meta?.declared?.provides) ? meta.declared.provides : []),
        ...(Array.isArray(meta?.declared?.replaces) ? meta.declared.replaces : []),
        ...(Array.isArray(item?.entrySpec?.options?.replaces) ? item.entrySpec?.options?.replaces : []),
      ];
      for (const svc of owned) if (typeof svc === "string" && svc) localOwnedServices.add(svc);
      if (item?.snapshot && host?.lifecycle) {
        host.lifecycle.storeSnapshot(item.id, item.snapshot);
      }
    }
    for (const key of [...remoteLink.extensionHandlers.keys()]) {
      const owner = key.split("\0", 1)[0];
      if (!assignedSet.has(owner)) remoteLink.extensionHandlers.delete(key);
    }
    if (devPlugins.size > 0) offConsole ??= forwardConsole((id) => devPlugins.has(id), (record) => notifyParent("worker.console", record));
    else offConsole = void offConsole?.();
    remoteSeams?.sync(params?.remoteSeams);
    syncRemoteServices(params?.remoteServices);
    const dropped = host ? [...host.ctx.loader.entries()].filter((entry) => !assignedSet.has(entry.options.id)) : [];
    try {
      await host?.applyEntries?.(hydrateWorkerEntries(entries));
      await disposed(dropped);
    } finally {
      round = Math.max(round, params?.round ?? 0);
      reportState();
    }
    await host?.settle();
    await settleFibers();
    await remoteLink.flushInit();
    reportState();
    return true;
  }
  if (!host) throw serviceError("not-ready", "worker host is not ready");
  if (method === "plugin.call") return host.ctx.clients.call(params.plugin, params.method, params.params, params.window ?? "");
  if (method === "client.wake") return host.wakeClient(params.plugin, params.window ?? "");
  if (method === "command.run") {
    const ext = remoteLink.extensionHandlers.get(`${params.plugin}\0${params.command}`);
    if (ext) return invokeRemoteCallback(ext, params.args);
    return host.commands.run({ plugin: params.plugin, command: params.command, args: params.args });
  }
  if (method === "command.view") return host.commands.views.view(params);
  if (method === "command.action") return host.commands.views.action(params);
  if (method === "command.closeView") return host.commands.views.closeView(params);
  if (method === "service.invoke") {
    return host.serviceHub.invoke(params.service, params.method, params.params, params.caller ?? {}, {
      timeoutMs: params.timeoutMs,
      onProgress: sendProgress,
    });
  }
  if (method === "lifecycle.capture") return host.lifecycle.capture(params.plugin, params.context);
  if (method === "access") return host.access(params.plugin);
  if (method === "locale") {
    host.locale.set(params?.locale);
    return host.locale.current();
  }
  if (method === "power") {
    host.setPowerPolicy(params ?? null);
    retimeBeats(params?.heartbeatMs);
    return true;
  }
  if (method === "dev.listening" || method === "dev.emit") return answerDevRequest(host, method, params);
  if (method === "rpc.deliver") {
    const fn = rpcHandlers.get(params?.method);
    return fn ? fn(params?.params) : null;
  }
  if (method === "window.call") {
    for (const ext of host.extensions) {
      const handled = ext.windowCall?.(params.method, params.params, params.window, params.plugin);
      if (handled) return handled.value;
    }
    return undefined;
  }
  if (method === "stop") {
    remoteSeams?.dispose();
    unguardNet?.();
    await host.stop();
    process.exit(0);
  }
  throw serviceError("no-method", `worker child has no method ${method}`);
}

port.on("message", async (msg) => {
  if (!msg || typeof msg !== "object") return;
  if (msg.type === "result") {
    const entry = pending.get(msg.id);
    if (!entry) return;
    pending.delete(msg.id);
    if (msg.error) entry.reject(Object.assign(new Error(msg.error.message ?? "failed"), { code: msg.error.code ?? "failed", data: msg.error.data }));
    else entry.resolve(msg.result);
    return;
  }
  if (msg.type === "progress") {
    pending.get(msg.id)?.onProgress?.(msg.data);
    return;
  }
  if (msg.type === "notify") {
    if (msg.method === "service") host?.serviceHub?.deliver?.(msg.params?.service, msg.params?.event, msg.params?.data, msg.params?.plugin);
    else if (msg.method === "worker.interest") host?.serviceHub?.setRemoteInterest?.(msg.params?.service, msg.params?.events);
    else if (msg.method === "worker.services") syncRemoteServices(msg.params?.services);
    else if (msg.method === "worker.seamsAvailable") remoteSeams?.sync(msg.params?.seams);
    else if (rpcHandlers.has(msg.method)) void rpcHandlers.get(msg.method)(msg.params);
    return;
  }
  if (msg.type === "call") {
    try {
      const result = await handleParentRequest(msg.method, msg.params, (chunk) => {
        port.postMessage({ type: "progress", id: msg.id, data: chunk ?? null });
      });
      port.postMessage({ type: "result", id: msg.id, result: result === undefined ? null : result });
    } catch (error) {
      port.postMessage({
        type: "result",
        id: msg.id,
        error: {
          code: error?.code ?? "failed",
          message: String(error?.message ?? error),
          ...(error?.data === undefined ? {} : { data: error.data }),
        },
      });
    }
  }
});

process.on("uncaughtException", (error) => {
  const id = currentPlugin() ?? (host ? blame(host.ctx, error) : null);
  if (id && assignedSet.has(id)) {
    host?.fault(id, error);
    reportState();
    notifyParent("worker.fault", { plugin: id, message: String(error?.stack ?? error) });
    return;
  }
  notifyParent("worker.fatal", { message: String(error?.stack ?? error) });
  process.exit(1);
});

process.on("unhandledRejection", (reason) => {
  const id = currentPlugin() ?? (host ? blame(host.ctx, reason) : null);
  if (id && assignedSet.has(id)) {
    host?.fault(id, reason);
    reportState();
    notifyParent("worker.fault", { plugin: id, message: String(reason?.stack ?? reason) });
  }
});

unguardNet = installNetGuard({
  strictAll: false,
  shouldInterceptPlugin: (id) => Boolean(id && assignedSet.has(id) && !officialPlugin(host?.ctx, id)),
  sendSerialized: (req) => callParent("net.fetch", req),
});

host = await startHost({
  dir: bootData.dir,
  config: bootData.config ?? "plugins.yml",
  builtins: null,
  dataDir: bootData.dataDir ?? null,
  appVersion: bootData.appVersion ?? null,
  locale: bootData.locale ?? "zh-CN",
  apiNames: bootData.apiNames ?? [],
  tier: "worker",
  onlyPlugin: assignedSet,
  remote: remoteLink,
  rpc: childRpc,
  memorySampling: false,
  watch: false,
  dev: Boolean(bootData.dev),
  onLog: (entry) => {
    const active = currentPlugin();
    const plugin = active && assignedSet.has(active) ? active : null;
    notifyParent("worker.log", plugin ? { ...entry, plugin } : entry);
  },
});
remoteLink.host = host;
remoteSeams = installRemoteSeams(host.ctx, remoteLink);
for (const ext of host.extensions) {
  ext.attachWindows?.({
    relay: true,
    connected: () => [],
    publish: (name, data) => notifyParent("window.publish", { name, data }),
  });
}
host.ctx.clients.onMessage((message) => notifyParent("clients.publish", message));
host.watchStatus(() => reportState(), 500);
await host.settle();
notifyParent("worker.ready", { pid: process.pid });
