import { AsyncResource, createHook } from "node:async_hooks";
import { parentPort, workerData } from "node:worker_threads";
import { currentPlugin, setScopeHooks } from "./access.mjs";
import { blame } from "./blame.mjs";
import { startHost } from "./kernel.mjs";
import { installNetGuard } from "./net-guard.mjs";
import { installRemoteExtensions, invokeRemoteCallback } from "../app/host.mjs";
import { serviceError } from "./services.mjs";

const port = parentPort;
const sharedSlot = workerData?.sharedBuffer ? new Int32Array(workerData.sharedBuffer) : null;
if (workerData && typeof workerData === "object") delete workerData.sharedBuffer;
const pluginIndexMap = new Map();
const activeStack = [];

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
  setScopeHooks(enterScope, leaveScope);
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
  Atomics.store(sharedSlot, 0, 1);
  setInterval(() => {
    Atomics.add(sharedSlot, 0, 1);
  }, workerData.heartbeatMs ?? 250).unref();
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

class WorkerRemoteLink {
  constructor() {
    this.host = null;
    this.listening = new Map();
    this.extensionHandlers = new Map();
    this.pendingInit = new Set();
  }

  install(ctx) {
    return installRemoteExtensions(ctx, this, { allowDefine: true });
  }

  trackInit(promise) {
    const task = Promise.resolve(promise)
      .catch(() => null)
      .finally(() => this.pendingInit.delete(task));
    this.pendingInit.add(task);
  }

  async flushInit() {
    while (this.pendingInit.size > 0) await Promise.all([...this.pendingInit]);
  }

  remoteService(name, method, params, caller, options = {}) {
    return callParent(
      "service.call",
      { service: name, method, params: params ?? null, plugin: caller?.plugin ?? null, timeoutMs: options?.timeoutMs },
      options?.onProgress ?? null,
    );
  }

  listen(name, event, plugin = null) {
    const key = JSON.stringify([name, event, plugin]);
    const entry = this.listening.get(key) ?? { count: 0, on: null };
    this.listening.set(key, entry);
    entry.count += 1;
    entry.on ??= callParent("service.on", { service: name, event, plugin }).catch(() => void (entry.on = null));
    let released = false;
    return () => {
      if (released) return;
      released = true;
      entry.count -= 1;
      if (entry.count > 0 || this.listening.get(key) !== entry) return;
      this.listening.delete(key);
      void callParent("service.off", { service: name, event, plugin }).catch(() => null);
    };
  }

  onLocalProvide(provider) {
    if (!provider || provider.plugin === "host") return;
    this.trackInit(
      callParent("worker.provide", {
        plugin: provider.plugin,
        replacing: Boolean(provider.replacing),
        definition: {
          name: provider.definition.name,
          methods: provider.definition.methods,
          events: provider.definition.events,
        },
      }),
    );
  }

  onLocalLeave(provider) {
    if (!provider || provider.plugin === "host") return;
    void callParent("worker.unprovide", {
      plugin: provider.plugin,
      service: provider.definition.name,
    }).catch(() => null);
  }

  onLocalEmit(plugin, service, event, data, targetPlugin) {
    if (!plugin || plugin === "host") return;
    notifyParent("worker.emitService", { plugin, service, event, data: data ?? null, targetPlugin: targetPlugin ?? null });
  }
}

const rpcHandlers = new Map();
const childRpc = {
  handle(method, fn) {
    rpcHandlers.set(method, fn);
  },
  call(method, params, options) {
    return callParent("rpc.call", { method, params: params ?? null }, options?.onProgress ?? null);
  },
  notify(method, params) {
    notifyParent("rpc.notify", { method, params: params ?? null });
  },
};

const assignedSet = new Set();
let connectedWindows = ["island", "settings"];
let host = null;
const remoteLink = new WorkerRemoteLink();
let unguardNet = null;

function reportState() {
  if (!host) return;
  notifyParent("worker.state", {
    plugins: host.status().filter((s) => assignedSet.has(s.id)),
    timers: host.timers(),
  });
}

async function handleParentRequest(method, params, sendProgress) {
  if (method === "worker.assign") {
    const entries = Array.isArray(params?.plugins) ? params.plugins : [];
    assignedSet.clear();
    for (const item of entries) {
      if (typeof item?.id === "string" && Number.isInteger(item?.index)) {
        pluginIndexMap.set(item.id, item.index);
        assignedSet.add(item.id);
      }
      if (item?.snapshot && host?.lifecycle) {
        host.lifecycle.storeSnapshot(item.id, item.snapshot);
      }
    }
    await host?.reapplyConfig?.(assignedSet);
    await host?.settle();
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
    return true;
  }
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
    else if (msg.method === "windows.connected" && Array.isArray(msg.params?.windows)) connectedWindows = msg.params.windows;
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
  shouldInterceptPlugin: (id) => Boolean(id && assignedSet.has(id)),
  sendSerialized: (req) => callParent("net.fetch", req),
});

host = await startHost({
  dir: workerData.dir,
  config: workerData.config ?? "plugins.yml",
  builtins: null,
  dataDir: workerData.dataDir ?? null,
  appVersion: workerData.appVersion ?? null,
  locale: workerData.locale ?? "zh-CN",
  apiNames: workerData.apiNames ?? [],
  tier: "worker",
  onlyPlugin: assignedSet,
  remote: remoteLink,
  rpc: childRpc,
  memorySampling: false,
  watch: false,
  dev: Boolean(workerData.dev),
  onLog: (entry) => notifyParent("worker.log", entry),
});
remoteLink.host = host;
for (const ext of host.extensions) {
  ext.attachWindows?.({
    connected: () => connectedWindows,
    publish: (name, data) => notifyParent("window.publish", { name, data }),
  });
}
host.ctx.clients.onMessage((message) => notifyParent("clients.publish", message));
host.watchStatus(() => reportState(), 500);
await host.settle();
notifyParent("worker.ready", { pid: process.pid });
