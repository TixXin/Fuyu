import { pluginId } from "./clients.mjs";
import { ControlledNetGateway } from "./net-gateway.mjs";
import { declaresHost } from "./net-policy.mjs";
import { entryOf, installInjectableAccessor } from "./owner.mjs";
import { SOURCE } from "./sources.mjs";

export { declaresHost };

const INITIAL_FETCH = globalThis.fetch;

export class ControlledHttp {
  constructor({
    fetchImpl = INITIAL_FETCH,
    useRealTransport = fetchImpl === INITIAL_FETCH,
    upstreamProxy = null,
    rulesOf = null,
    blockedPorts = () => [],
    resolveExternalToken = null,
    onAllowed = null,
  } = {}) {
    this.fetchImpl = fetchImpl;
    this.undeclared = new Map();
    this.watchers = new Set();
    this.gateway = new ControlledNetGateway({
      fetchImpl,
      useRealTransport,
      upstreamProxy,
      blockedPorts,
      resolveExternalToken,
      rulesOf: (plugin) => (rulesOf ? rulesOf(plugin) : null),
      onBlocked: (plugin, host) => this.recordBlocked(plugin, host),
      onAllowed,
    });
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

  fetch(ctx, input, init) {
    const invoke = () => (init === undefined ? this.fetchImpl(input) : this.fetchImpl(input, init));
    const entry = entryOf(ctx);
    const meta = entry?.options?.[SOURCE];
    if (!meta || meta.source === "builtin" || !meta.declared) {
      return Promise.resolve().then(invoke);
    }
    const id = entry.options.id ?? pluginId(ctx);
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
