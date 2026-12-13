import { PEER_WINDOW } from "../protocol.mjs";
import { PEER_TIMEOUT_MS, PeerLink, unavailableError } from "./peer-link.mjs";
import { subscriberId } from "./service-interest.mjs";
import { serviceError } from "./services.mjs";
import { SOURCE } from "./sources.mjs";

export { PEER_TIMEOUT_MS, PeerLink, unavailableError };
export const TIERS = ["all", "main", "restricted", "worker", "process"];
export const TIER = Symbol.for("fuyu.plugin-tier");
export const RESTRICTED_REASON = "installed by hand, so it runs in the restricted plugin host";
export const UNAVAILABLE = ["windows", "island", "settings", "activities", "mcp", "tray", "uri", "process"];

export function restrictedEntry(options) {
  if (options === null || typeof options !== "object") return false;
  if (options.trusted === true) return false;
  if (options.source === "manual") return options.verified !== true;
  if (options.source === "market") return options.unreviewed === true;
  return false;
}

function matchesOnly(id, onlyPlugin) {
  if (!onlyPlugin) return true;
  if (onlyPlugin instanceof Set) return onlyPlugin.has(id);
  if (Array.isArray(onlyPlugin)) return onlyPlugin.includes(id);
  return id === onlyPlugin;
}

function isThirdPartyOption(options) {
  return options?.kind !== "essential" && options?.kind !== "builtin";
}

export function withTier(entries, tier, onlyPlugin = null) {
  if (!Array.isArray(entries) || tier === "all") return entries;
  if (tier === "restricted") return entries.filter((options) => restrictedEntry(options) && matchesOnly(options?.id, onlyPlugin));
  if (tier === "worker" || tier === "process") {
    return entries.filter((options) => !restrictedEntry(options) && isThirdPartyOption(options) && matchesOnly(options?.id, onlyPlugin));
  }
  return entries.map((options) => {
    if (restrictedEntry(options)) return { ...options, [TIER]: "restricted" };
    if (!isThirdPartyOption(options)) return options;
    const meta = options?.[SOURCE];
    if (meta?.rejected) return options;
    const hasHost = Boolean(meta?.host || options?.host || (!options?.source && options?.name));
    if (!hasHost) return options;
    const iso = options?.isolation ?? meta?.isolation ?? "worker";
    return { ...options, [TIER]: iso === "process" ? "process" : "worker" };
  });
}

function mergeUndeclared(a, b) {
  if (!a) return b;
  if (!b) return a;
  const net = [...new Set([...(a.network ?? []), ...(b.network ?? [])])];
  return { ...a, ...b, ...(net.length ? { network: net } : {}) };
}

export class PeerHub {
  constructor({ timeoutMs = PEER_TIMEOUT_MS } = {}) {
    this.timeoutMs = timeoutMs;
    this.windows = null;
    this.statuses = new Map();
    this.pending = new Map();
    this.next = 0;
    this.watchers = new Set();
    this.restricted = () => [];
    this.failure = null;
    this.failures = new Map();
    this.serviceHub = null;
    this.netGateway = null;
    this.pushRpc = null;
    this.rpcConnected = new Set();
  }

  starting(plugin = null) {
    if (typeof plugin === "string" && plugin) {
      if (!this.failures.delete(plugin)) return;
      this.changed();
      return;
    }
    if (this.failure === null && this.failures.size === 0) return;
    this.failure = null;
    this.failures.clear();
    this.changed();
  }

  down(reason, plugin = null) {
    const text = typeof reason === "string" && reason.trim() ? reason.trim() : "the restricted plugin host exited before it was ready";
    if (typeof plugin === "string" && plugin) {
      this.rpcConnected.delete(plugin);
      this.gone(plugin);
      if (this.failures.get(plugin) === text) return;
      this.failures.set(plugin, text);
      this.changed();
      return;
    }
    this.rpcConnected.clear();
    if (this.failure === text) return;
    this.failure = text;
    this.changed();
  }

  attach(windows, restricted, { netGateway = null, pushRpc = null } = {}) {
    this.windows = windows;
    this.restricted = restricted;
    this.netGateway = netGateway ?? this.netGateway;
    this.pushRpc = pushRpc ?? this.pushRpc;
  }

  isRestricted(plugin) {
    return typeof plugin === "string" && this.restricted().includes(plugin);
  }

  connected(plugin = null) {
    if (plugin && this.rpcConnected.has(plugin)) return true;
    if (!plugin && this.rpcConnected.size > 0) return true;
    return Boolean(this.windows?.peerConnected(plugin));
  }

  rpcSubscribers() {
    return [...this.rpcConnected].map((id) => subscriberId(PEER_WINDOW, id));
  }

  forwardWindowPublish(name, data, options) {
    if (!this.pushRpc || this.rpcConnected.size === 0) return;
    if (options?.privilegedOnly || (options?.plugin && !options?.peer)) return;
    const target = options?.peerPlugin ?? (typeof data?.plugin === "string" && data.plugin ? data.plugin : null);
    if (target) {
      if (this.rpcConnected.has(target)) this.pushRpc({ plugin: target, name, data });
      return;
    }
    for (const plugin of this.rpcConnected) this.pushRpc({ plugin, name, data });
  }

  statusOf(id) {
    return this.statuses.get(id) ?? null;
  }

  running(id) {
    return this.statusOf(id)?.state === "running";
  }

  watch(listener) {
    this.watchers.add(listener);
    return () => this.watchers.delete(listener);
  }

  changed() {
    for (const listener of this.watchers) listener();
  }

  gone(scope = null) {
    if (typeof scope === "string" && scope) {
      this.rpcConnected.delete(scope);
      this.statuses.delete(scope);
      for (const [id, call] of this.pending) {
        if (call.plugin === scope) call.fail(serviceError("peer-gone", "the restricted plugin host went away", { request: id, plugin: scope }));
      }
      this.serviceHub?.dropSubscriber?.(subscriberId(PEER_WINDOW, scope));
      this.serviceHub?.root?.emit?.("plugin-base/remote-plugin-gone", scope);
      this.changed();
      return;
    }
    this.rpcConnected.clear();
    this.statuses.clear();
    for (const [id, call] of this.pending) call.fail(serviceError("peer-gone", "the restricted plugin host went away", { request: id }));
    this.serviceHub?.dropSubscriber?.(PEER_WINDOW);
    this.serviceHub?.root?.emit?.("plugin-base/peer-gone");
    this.changed();
  }

  request(kind, payload) {
    const plugin = typeof payload?.plugin === "string" && payload.plugin ? payload.plugin : null;
    if (!this.connected(plugin)) return Promise.reject(serviceError("not-ready", "the restricted plugin host is not connected", { kind }));
    const id = `p${++this.next}`;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => call.fail(serviceError("timeout", `the restricted plugin host did not answer ${kind} within ${this.timeoutMs} ms`, { kind })), this.timeoutMs);
      timer.unref?.();
      const call = {
        plugin,
        done: (value) => {
          clearTimeout(timer);
          this.pending.delete(id);
          resolve(value);
        },
        fail: (error) => {
          clearTimeout(timer);
          this.pending.delete(id);
          reject(error);
        },
      };
      this.pending.set(id, call);
      const data = { id, kind, ...payload };
      if (plugin && this.rpcConnected.has(plugin) && this.pushRpc) {
        this.pushRpc({ plugin, name: "peer.request", data });
      } else {
        this.windows.publish("peer.request", data, { peer: true, ...(plugin ? { peerPlugin: plugin } : {}) });
      }
    });
  }

  forPlugin(kind, plugin, payload) {
    return this.isRestricted(plugin) ? this.request(kind, { plugin, ...payload }) : null;
  }

  async call(method, params, serviceHub, peerInfo = null) {
    const scope = typeof peerInfo === "object" && peerInfo !== null ? (peerInfo.scope ?? null) : null;
    if (peerInfo?.viaRpc && scope) this.rpcConnected.add(scope);
    const allowedForScope = (plugin) => typeof plugin === "string" && this.isRestricted(plugin) && (scope === null || plugin === scope);
    this.serviceHub = serviceHub ?? this.serviceHub;
    if (method === "peer.state") {
      if (scope !== null) {
        const list = Array.isArray(params?.plugins) ? params.plugins : [];
        if (list.some((item) => item?.id && item.id !== scope)) {
          throw serviceError("forbidden", `the restricted plugin host for ${scope} cannot report state for another plugin`);
        }
        const match = list.find((item) => item?.id === scope);
        if (match && this.isRestricted(scope)) this.statuses.set(scope, { ...match, tier: "restricted" });
        else this.statuses.delete(scope);
        this.failures.delete(scope);
      } else {
        const next = new Map();
        for (const status of Array.isArray(params?.plugins) ? params.plugins : []) {
          if (this.isRestricted(status?.id)) next.set(status.id, { ...status, tier: "restricted" });
        }
        this.statuses = next;
        this.failure = null;
      }
      this.serviceHub?.root?.emit?.("plugin-base/peer-state", this.statuses);
      this.changed();
      return true;
    }
    if (method === "peer.result") {
      const call = this.pending.get(params?.id);
      if (!call) return false;
      if (scope !== null && call.plugin && call.plugin !== scope) {
        throw serviceError("forbidden", `the restricted plugin host for ${scope} cannot answer for ${call.plugin}`);
      }
      if (params.error) call.fail(Object.assign(new Error(String(params.error.message ?? "failed")), { code: params.error.code ?? "failed", data: params.error.data }));
      else call.done(params.value ?? null);
      return true;
    }
    if (method === "net.fetch") {
      const targetPlugin = scope ?? (typeof params?.plugin === "string" ? params.plugin : "");
      if (!allowedForScope(targetPlugin)) {
        throw serviceError("forbidden", `the restricted plugin host cannot fetch for ${String(params?.plugin)}`);
      }
      if (!this.netGateway) {
        throw serviceError("network-gateway-unavailable", "controlled network gateway is not available");
      }
      return this.netGateway.serializeExecute({ ...params, plugin: targetPlugin });
    }
    if (method === "service.call") {
      if (!allowedForScope(params?.plugin)) throw serviceError("forbidden", `the restricted plugin host cannot call for ${String(params?.plugin)}`);
      if (params?.service === "approvals/v1") throw serviceError("forbidden", "a plugin installed by hand cannot access approvals/v1; install it from the market or trust it on the plugins page", { service: "approvals/v1" });
      if (params?.service === "pointer-monitor/v1") throw serviceError("forbidden", "a plugin installed by hand cannot access pointer-monitor/v1; install it from the market or trust it on the plugins page", { service: "pointer-monitor/v1" });
      if (
        params?.service === "system-control/v1" &&
        ["setVolume", "setMuted", "setAudioOutput", "setBrightness", "setKeepAwake", "launchApp", "trimMemoryApps"].includes(params?.method)
      ) {
        throw serviceError("forbidden", "a plugin installed by hand cannot write via system-control/v1; install it from the market or trust it on the plugins page", { service: "system-control/v1", method: params.method });
      }
      return serviceHub.callFromWindow(params, PEER_WINDOW, params.plugin);
    }
    if (method === "service.on" || method === "service.off") {
      const plugin = typeof params?.plugin === "string" ? params.plugin : "";
      if (!plugin || (scope !== null && plugin !== scope) || (method === "service.on" && !this.isRestricted(plugin))) {
        throw serviceError("forbidden", `the restricted plugin host cannot subscribe for ${String(params?.plugin)}`);
      }
      if (method === "service.on" && params?.service === "approvals/v1") throw serviceError("forbidden", "a plugin installed by hand cannot access approvals/v1; install it from the market or trust it on the plugins page", { service: "approvals/v1" });
      if (method === "service.on" && params?.service === "pointer-monitor/v1") throw serviceError("forbidden", "a plugin installed by hand cannot access pointer-monitor/v1; install it from the market or trust it on the plugins page", { service: "pointer-monitor/v1" });
      return serviceHub.windowCall(method, params, PEER_WINDOW, plugin);
    }
    throw serviceError("forbidden", `the restricted plugin host cannot call ${method}`);
  }

  merge(statuses) {
    return statuses.map((status) => {
      if (status.blocked?.by !== "tier" || (status.blocked?.tier && status.blocked.tier !== "restricted")) return status;
      const reported = this.statusOf(status.id);
      if (reported) {
        const undeclared = mergeUndeclared(status.undeclared, reported.undeclared);
        return { ...reported, kind: status.kind, source: status.source, ...(undeclared ? { undeclared } : {}) };
      }
      const failed = this.failures.get(status.id) ?? this.failure;
      if (failed) {
        return { ...status, state: "failed", tier: "restricted", error: failed, reason: failed };
      }
      return { ...status, state: "loading", tier: "restricted", reason: this.connected(status.id) ? RESTRICTED_REASON : "waiting for the restricted plugin host to start" };
    });
  }
}
