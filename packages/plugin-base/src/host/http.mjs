import { pluginId } from "./clients.mjs";
import { normalizeFetchRequest, serializedToResponse } from "./net-client-req.mjs";
import { declaresHost } from "./net-policy.mjs";
import { entryOf, installInjectableAccessor } from "./owner.mjs";
import { SOURCE } from "./sources-key.mjs";

export { declaresHost };

const INITIAL_FETCH = globalThis.fetch;

export class ControlledHttp {
  static async create(options = {}) {
    if (typeof options.remoteNetFetch === "function") {
      return new ControlledHttp(options);
    }
    const { ControlledNetGateway } = await import("./net-gateway.mjs");
    return new ControlledHttp({ ...options, GatewayClass: ControlledNetGateway });
  }

  constructor({
    fetchImpl = INITIAL_FETCH,
    useRealTransport = fetchImpl === INITIAL_FETCH,
    upstreamProxy = null,
    rulesOf = null,
    blockedPorts = () => [],
    resolveExternalToken = null,
    onAllowed = null,
    remoteNetFetch = null,
    GatewayClass = null,
  } = {}) {
    this.fetchImpl = fetchImpl;
    this.remoteNetFetch = typeof remoteNetFetch === "function" ? remoteNetFetch : null;
    this.undeclared = new Map();
    this.watchers = new Set();
    this.gateway = GatewayClass
      ? new GatewayClass({
          fetchImpl,
          useRealTransport,
          upstreamProxy,
          blockedPorts,
          resolveExternalToken,
          rulesOf: (plugin) => (rulesOf ? rulesOf(plugin) : null),
          onBlocked: (plugin, host) => this.recordBlocked(plugin, host),
          onAllowed,
        })
      : null;
  }

  recordBlocked(plugin, host) {
    if (!plugin || !host) return;
    let set = this.undeclared.get(plugin);
    if (!set) this.undeclared.set(plugin, (set = new Set()));
    const before = set.size;
    set.add(host);
    if (set.size !== before) this.notifyWatchers();
  }

  install(ctx) {
    const http = this;
    const offInit = ctx.on("loader/entry-init", (entry) => {
      const id = entry?.options?.id;
      if (id && this.undeclared.delete(id)) this.notifyWatchers();
    });
    const unaccess = installInjectableAccessor(ctx, "http", function () {
      const caller = this;
      return Object.freeze({
        fetch: (input, init) => http.fetch(caller, input, init),
      });
    });
    return () => {
      offInit();
      void unaccess();
    };
  }

  async fetch(ctx, input, init) {
    const invoke = () => (init === undefined ? this.fetchImpl(input) : this.fetchImpl(input, init));
    const entry = entryOf(ctx);
    const meta = entry?.options?.[SOURCE];
    if (!meta || (!meta.declared && !Array.isArray(meta.network))) {
      return invoke();
    }
    const id = entry.options.id ?? pluginId(ctx);
    if (this.remoteNetFetch) {
      const normalized = await normalizeFetchRequest(input, init);
      try {
        const res = await this.remoteNetFetch({ plugin: id, ...normalized });
        return serializedToResponse(res);
      } catch (err) {
        if (err?.code === "undeclared-network" && err?.host) {
          this.recordBlocked(id, err.host);
        }
        throw err;
      }
    }
    return this.gateway.execute({ plugin: id, input, init });
  }

  undeclaredOf(plugin) {
    return [...(this.undeclared.get(plugin) ?? [])];
  }

  watch(listener) {
    this.watchers.add(listener);
    return () => this.watchers.delete(listener);
  }

  notifyWatchers() {
    for (const listener of this.watchers) listener();
  }
}
