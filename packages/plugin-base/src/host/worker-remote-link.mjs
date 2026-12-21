import { installRemoteExtensions } from "../app/host.mjs";

export class WorkerRemoteLink {
  constructor({ callParent, notifyParent, dropRemoteServiceToken }) {
    this.host = null;
    this.callParent = callParent;
    this.notifyParent = notifyParent;
    this.dropRemoteServiceToken = dropRemoteServiceToken;
    this.listening = new Map();
    this.extensionHandlers = new Map();
    this.pendingInit = new Set();
  }

  install(ctx) {
    return installRemoteExtensions(ctx, this, { allowDefine: true });
  }

  netFetch(req) {
    return this.callParent("net.fetch", req);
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
    return this.callParent(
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
    entry.on ??= this.callParent("service.on", { service: name, event, plugin }).catch(() => void (entry.on = null));
    let released = false;
    return () => {
      if (released) return;
      released = true;
      entry.count -= 1;
      if (entry.count > 0 || this.listening.get(key) !== entry) return;
      this.listening.delete(key);
      void this.callParent("service.off", { service: name, event, plugin }).catch(() => null);
    };
  }

  beforeLocalProvide(name) {
    this.dropRemoteServiceToken(name);
  }

  onLocalProvide(provider) {
    if (!provider || provider.plugin === "host") return;
    this.dropRemoteServiceToken(provider.definition.name);
    this.trackInit(
      this.callParent("worker.provide", {
        plugin: provider.plugin,
        replacing: Boolean(provider.replacing),
        definition: { name: provider.definition.name, methods: provider.definition.methods, events: provider.definition.events },
      }),
    );
  }

  onLocalLeave(provider) {
    if (!provider || provider.plugin === "host") return;
    void this.callParent("worker.unprovide", { plugin: provider.plugin, service: provider.definition.name }).catch(() => null);
  }

  onLocalEmit(plugin, service, event, data, targetPlugin) {
    if (!plugin || plugin === "host") return;
    this.notifyParent("worker.emitService", { plugin, service, event, data: data ?? null, targetPlugin: targetPlugin ?? null });
  }
}
