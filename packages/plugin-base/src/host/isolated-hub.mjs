import { randomBytes, timingSafeEqual } from "node:crypto";
import { closePluginWindows, releasePluginWindows } from "./plugin-window-calls.mjs";
import { anySubscribed, subscriberId } from "./service-interest.mjs";
import { serviceError } from "./services.mjs";
import { SOURCE } from "./sources.mjs";
import { emitRemoteService, mergeReportedStatus, mountRemoteProvider, publishSubHostWindowEvent, unmountRemoteProviders, verifyRpcOwnership } from "./worker-slot.mjs";

export const PROCESS_WINDOW = "process";
export const PROCESS_REASON = 'declares fuyu.isolation "process", so it runs in a dedicated plugin process';

function sameToken(a, b) {
  if (typeof a !== "string" || typeof b !== "string" || a.length !== b.length) return false;
  return timingSafeEqual(Buffer.from(a), Buffer.from(b));
}

export class IsolatedProcessHub {
  constructor({ timeoutMs = 30_000, faultNotifier = null } = {}) {
    Object.assign(this, {
      timeoutMs, faultNotifier,
      tokens: new Map(), tokensByPlugin: new Map(), rpcConnected: new Set(),
      statuses: new Map(), timersByPlugin: new Map(), pending: new Map(), nextId: 0,
      remoteProviders: new Map(), watchers: new Set(),
      activeIds: () => [], entryOfId: () => null, gate: null, serviceHub: null,
      netGateway: null, lifecycle: null, logs: null, devLog: null, onClientMessage: null,
      windows: null, extensions: null, rpc: null, pushRpc: null, offServicesWatch: null, stopped: false,
    });
  }

  attach(deps) {
    this.offServicesWatch?.();
    Object.assign(this, deps);
    this.offServicesWatch = this.serviceHub?.watch?.(() => this.broadcastServices()) ?? null;
  }

  hostServiceNames(excludePlugin = null) {
    if (!this.serviceHub) return [];
    const all = [...new Set([...(this.serviceHub.builtins?.keys() ?? []), ...(this.serviceHub.providers?.keys() ?? [])])];
    return excludePlugin ? all.filter((name) => this.remoteProviders.get(name)?.plugin !== excludePlugin) : all;
  }

  broadcastServices() {
    for (const plugin of new Set([...this.rpcConnected, ...this.tokensByPlugin.keys()])) {
      if (this.connected(plugin)) this.pushToPlugin(plugin, "isolated.services", { services: this.hostServiceNames(plugin) });
    }
  }

  watch(listener) { this.watchers.add(listener); return () => this.watchers.delete(listener); }
  changed() { for (const listener of this.watchers) listener(); }
  isManaged(plugin) { return typeof plugin === "string" && this.activeIds().includes(plugin); }

  closeWindows(plugin) {
    if (!this.stopped) closePluginWindows(this.rpc, plugin);
  }

  issueToken(plugin) {
    if (typeof plugin !== "string" || !plugin) throw new TypeError("IsolatedProcessHub.issueToken requires a plugin id");
    const prev = this.tokensByPlugin.get(plugin);
    if (prev) this.tokens.delete(prev);
    const token = randomBytes(32).toString("hex");
    this.tokensByPlugin.set(plugin, token);
    this.tokens.set(token, plugin);
    return token;
  }

  revokeToken(plugin) {
    const prev = this.tokensByPlugin.get(plugin);
    if (prev) {
      this.tokensByPlugin.delete(plugin);
      this.tokens.delete(prev);
    }
    this.rpcConnected.delete(plugin);
    this.gone(plugin);
  }

  pluginForToken(given) {
    if (typeof given !== "string" || !given) return null;
    for (const [candidate, plugin] of this.tokens) {
      if (sameToken(given, candidate)) return plugin;
    }
    return null;
  }

  connected(plugin) { return this.rpcConnected.has(plugin) || Boolean(this.windows?.peerConnected(plugin)); }
  statusOf(id) { return this.statuses.get(id) ?? null; }
  running(id) { return this.statusOf(id)?.state === "running"; }
  timers() { return Object.fromEntries(this.timersByPlugin.entries()); }
  subscribers() { return [...this.rpcConnected].map((id) => subscriberId(PROCESS_WINDOW, id)); }

  forwardWindowPublish(name, data, options) {
    if (name !== "service" || options?.privilegedOnly || options?.peer) return;
    if (options?.plugin) {
      if (this.rpcConnected.has(options.plugin)) this.pushToPlugin(options.plugin, "service", { ...data, plugin: options.plugin });
      return;
    }
    for (const id of this.rpcConnected) if (anySubscribed(options?.subscribers, PROCESS_WINDOW, [id])) this.pushToPlugin(id, "service", data);
  }

  merge(statuses) {
    return statuses.map((status) => {
      if (status.blocked?.by !== "tier" || status.blocked?.tier !== "process") return status;
      const reported = this.statusOf(status.id);
      if (reported) return mergeReportedStatus(status, reported, "process");
      return {
        ...status,
        state: "loading",
        tier: "process",
        reason: this.connected(status.id) ? PROCESS_REASON : "waiting for the isolated plugin process to start",
      };
    });
  }

  gone(plugin) {
    if (typeof plugin !== "string" || !plugin) return;
    this.statuses.delete(plugin);
    this.timersByPlugin.delete(plugin);
    this.dropProvidersForPlugin(plugin);
    this.serviceHub?.dropSubscriber?.(subscriberId(PROCESS_WINDOW, plugin));
    this.serviceHub?.root?.emit?.("plugin-base/remote-plugin-gone", plugin);
    for (const [id, call] of [...this.pending.entries()]) {
      if (call.plugin === plugin) call.fail(serviceError("peer-gone", `isolated plugin process for ${plugin} went away`, { request: id, plugin }));
    }
    this.changed();
  }

  down({ plugin, kind = "crash", reason = "the isolated plugin process exited unexpectedly" }) {
    if (typeof plugin !== "string" || !plugin) return false;
    this.revokeToken(plugin);
    if (kind === "overloaded") {
      if (!this.stopped) releasePluginWindows(this.rpc, plugin);
      return true;
    }
    if (!this.gate?.blocked.has(plugin)) {
      this.gate?.block(plugin, {
        state: "auto-disabled",
        at: Date.now(),
        blocked: { by: kind, isolation: "process" },
        reason,
      });
      const displayName = this.entryOfId(plugin)?.options?.[SOURCE]?.displayName ?? null;
      void this.faultNotifier?.notify({ pluginId: plugin, displayName, kind });
    }
    this.changed();
    return true;
  }

  pushToPlugin(plugin, name, data) {
    if (this.rpcConnected.has(plugin) && this.pushRpc) {
      this.pushRpc({ plugin, name, data });
      return;
    }
    this.windows?.publish(name, data, { peer: true, peerPlugin: plugin });
  }

  request(kind, plugin, payload = {}, { timeoutMs = this.timeoutMs } = {}) {
    if (!this.connected(plugin)) {
      return Promise.reject(serviceError("not-ready", `isolated plugin process for ${plugin} is not connected`, { kind, plugin }));
    }
    const id = `iso${++this.nextId}`;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        call.fail(serviceError("timeout", `isolated plugin process for ${plugin} did not answer ${kind} within ${timeoutMs} ms`, { kind, plugin }));
      }, timeoutMs);
      timer.unref?.();
      const call = {
        plugin,
        done: (val) => {
          clearTimeout(timer);
          this.pending.delete(id);
          resolve(val);
        },
        fail: (err) => {
          clearTimeout(timer);
          this.pending.delete(id);
          reject(err);
        },
      };
      this.pending.set(id, call);
      this.pushToPlugin(plugin, "isolated.request", { id, kind, plugin, ...payload });
    });
  }

  forPlugin(kind, plugin, payload, options) {
    return this.isManaged(plugin) ? this.request(kind, plugin, payload, options) : null;
  }

  async handleCall(plugin, method, params) {
    if (!plugin || !this.isManaged(plugin)) throw serviceError("forbidden", `unmanaged isolated plugin ${String(plugin)}`);
    this.rpcConnected.add(plugin);
    const allowedSet = new Set([plugin]);

    if (method === "isolated.hello") {
      return { snapshot: this.lifecycle?.takeRawSnapshot?.(plugin) ?? null, remoteServices: this.hostServiceNames(plugin), dev: Boolean(this.devLog?.isDev(plugin)) };
    }
    if (method === "isolated.state") {
      const list = Array.isArray(params?.plugins) ? params.plugins : [];
      if (list.some((item) => item?.id && item.id !== plugin)) {
        throw serviceError("forbidden", `isolated process for ${plugin} cannot report state for another plugin`);
      }
      const match = list.find((item) => item?.id === plugin);
      const prev = this.statuses.get(plugin)?.state;
      if (match) this.statuses.set(plugin, { ...match, tier: "process" });
      if (prev === "running" && match?.state !== "running") this.serviceHub?.root?.emit?.("plugin-base/remote-plugin-gone", plugin);
      const timerCount = Number(params?.timers?.[plugin] ?? 0);
      if (timerCount > 0) this.timersByPlugin.set(plugin, timerCount);
      else this.timersByPlugin.delete(plugin);
      this.changed();
      return true;
    }
    if (method === "isolated.result") {
      const call = this.pending.get(params?.id);
      if (!call) return false;
      if (call.plugin !== plugin) throw serviceError("forbidden", `isolated process for ${plugin} cannot answer for ${call.plugin}`);
      if (params.error) call.fail(Object.assign(new Error(String(params.error.message ?? "failed")), { code: params.error.code ?? "failed", data: params.error.data }));
      else call.done(params.value ?? null);
      return true;
    }
    if (method === "isolated.log" && params?.entry) return (this.logs?.push(params.entry), this.devLog?.remoteLogger(plugin, params.entry), true);
    if (method === "isolated.console") return (this.devLog?.remoteConsole(plugin, params ?? {}), true);
    if (method === "isolated.fault") {
      this.devLog?.fault(plugin, String(params?.message ?? "isolated fault"));
      return (this.gate?.fault(plugin, new Error(String(params?.message ?? "isolated fault"))), true);
    }
    if (method === "clients.publish") return (this.onClientMessage?.({ plugin, topic: params?.topic, data: params?.data }), true);
    if (method === "window.publish") {
      publishSubHostWindowEvent({
        extensions: this.extensions, allowedPlugins: allowedSet, params,
        settleIsland: (res) => void this.request("window.call", plugin, { method: "island.result", params: res, window: "island", plugin: null }).catch(() => null),
      });
      return true;
    }
    if (method === "isolated.provide") return (this.registerRemoteProvider(plugin, params.definition, Boolean(params.replacing)), true);
    if (method === "isolated.unprovide") return (this.unregisterRemoteProvider(plugin, params.service), true);
    if (method === "isolated.emitService") return (emitRemoteService(this.remoteProviders, plugin, params), true);
    if (method === "service.call") {
      if (params?.plugin !== plugin) throw serviceError("forbidden", `isolated process for ${plugin} cannot call as ${params?.plugin}`);
      this.serviceHub?.allowed?.({ plugin }, params.service);
      return this.serviceHub.invoke(params.service, params.method, params.params, { plugin }, { timeoutMs: params.timeoutMs });
    }
    if (method === "service.on" || method === "service.off") {
      if (params?.plugin !== plugin) throw serviceError("forbidden", `isolated process for ${plugin} cannot subscribe as ${params?.plugin}`);
      return this.serviceHub.windowCall(method, params, PROCESS_WINDOW, plugin);
    }
    if (method === "net.fetch") {
      if (!this.netGateway) throw serviceError("network-gateway-unavailable", "network gateway is not available");
      return this.netGateway.serializeExecute({ ...params, plugin });
    }
    if (method === "rpc.call") {
      if (!this.rpc || !verifyRpcOwnership(params?.method, params?.params, allowedSet, this.entryOfId)) {
        throw serviceError("forbidden", `isolated process for ${plugin} cannot call Rust ${params?.method}`);
      }
      const answer = await this.rpc.call(params.method, params.params);
      if (params.method === "pluginKernel.windowOpen" && !this.isManaged(plugin)) this.closeWindows(plugin);
      return answer;
    }
    throw serviceError("no-method", `IsolatedProcessHub has no method ${method}`);
  }

  registerRemoteProvider(plugin, defSpec, replacing) {
    mountRemoteProvider({
      providers: this.remoteProviders,
      serviceHub: this.serviceHub,
      entry: this.entryOfId(plugin),
      plugin,
      defSpec,
      replacing,
      invokeRemote: (service, method, params, caller) => this.request("service.invoke", plugin, { service, method, params, caller }),
      onInterest: (service, events) => this.pushToPlugin(plugin, "isolated.interest", { service, events }),
    });
  }

  unregisterRemoteProvider(plugin, serviceName) {
    unmountRemoteProviders(this.remoteProviders, plugin, serviceName);
  }

  dropProvidersForPlugin(plugin) {
    unmountRemoteProviders(this.remoteProviders, plugin);
  }
}

export function attachMainTierRpc({ rpc, host, windows, RpcError, toRpcError }) {
  host.peer?.attach(windows, host.restrictedIds, {
    netGateway: host.netGateway,
    serviceHub: host.serviceHub,
    pushRpc: (payload) => rpc.notify("peer.push", payload),
  });
  if (host.isolated) {
    host.isolated.windows = windows;
    host.isolated.pushRpc = (payload) => rpc.notify("isolated.push", payload);
  }
  rpc.handle("peer.issue", (params) => {
    if (!host.peer) throw new RpcError("forbidden", "this host was not started with --tier main");
    const plugin = typeof params?.plugin === "string" && params.plugin ? params.plugin : null;
    if (plugin && !host.peer.isRestricted(plugin)) throw new RpcError("forbidden", `${plugin} is not a restricted plugin`);
    host.peer.starting(plugin);
    return { port: windows.port, proxyPort: host.netGateway.port, token: windows.issuePeerToken(plugin), ...(plugin ? { plugin } : {}) };
  });
  rpc.handle("peer.rpc", async (params) => {
    if (!host.peer) throw new RpcError("forbidden", "this host was not started with --tier main");
    const resolved = windows.resolvePeerToken(params?.token);
    if (!resolved) throw new RpcError("ERR_ACCESS_DENIED", "invalid or revoked peer token");
    try {
      return await host.peer.call(params?.method, params?.params, host.serviceHub, { scope: resolved.scope, viaRpc: true });
    } catch (error) {
      throw toRpcError(error);
    }
  });
  rpc.handle("peer.net", async (params) => {
    if (!host.peer) throw new RpcError("forbidden", "this host was not started with --tier main");
    const resolved = windows.resolvePeerToken(params?.token);
    if (!resolved) throw new RpcError("ERR_ACCESS_DENIED", "invalid or revoked peer token");
    try {
      return await host.peer.call("net.fetch", params, host.serviceHub, { scope: resolved.scope, viaRpc: true });
    } catch (error) {
      throw toRpcError(error);
    }
  });
  rpc.handle("peer.down", (params) => {
    if (!host.peer) throw new RpcError("forbidden", "this host was not started with --tier main");
    host.peer.down(params?.reason, typeof params?.plugin === "string" ? params.plugin : null);
    return true;
  });
  rpc.handle("isolated.issue", (params) => {
    if (!host.isolated) throw new RpcError("forbidden", "this host was not started with --tier main");
    const plugin = typeof params?.plugin === "string" && params.plugin ? params.plugin : "";
    if (!plugin || !host.isolated.isManaged(plugin)) throw new RpcError("forbidden", `${String(plugin)} is not an active isolated-process plugin`);
    return { port: windows.port, proxyPort: host.netGateway.port, token: host.isolated.issueToken(plugin), plugin, version: host.isolated.entryOfId(plugin)?.options?.[SOURCE]?.version ?? null };
  });
  rpc.handle("isolated.rpc", async (params) => {
    if (!host.isolated) throw new RpcError("forbidden", "this host was not started with --tier main");
    const plugin = host.isolated.pluginForToken(params?.token);
    if (!plugin) throw new RpcError("ERR_ACCESS_DENIED", "invalid or revoked isolated token");
    try {
      return await host.isolated.handleCall(plugin, params?.method, params?.params);
    } catch (error) {
      throw toRpcError(error);
    }
  });
  rpc.handle("isolated.net", async (params) => {
    if (!host.isolated) throw new RpcError("forbidden", "this host was not started with --tier main");
    const plugin = host.isolated.pluginForToken(params?.token);
    if (!plugin) throw new RpcError("ERR_ACCESS_DENIED", "invalid or revoked isolated token");
    try {
      return await host.isolated.handleCall(plugin, "net.fetch", params);
    } catch (error) {
      throw toRpcError(error);
    }
  });
  rpc.handle("isolated.down", (params) => {
    if (!host.isolated) throw new RpcError("forbidden", "this host was not started with --tier main");
    return host.isolated.down({ plugin: params?.plugin, kind: params?.kind, reason: params?.reason });
  });

  let prevRestricted = new Set(host.restrictedIds());
  let restrictedKey = JSON.stringify([...prevRestricted]);
  let prevIsolated = new Set(host.isolatedIds());
  let isolatedKey = JSON.stringify([...prevIsolated]);
  const syncRosters = () => {
    if (host.peer) {
      const ids = host.restrictedIds();
      const key = JSON.stringify(ids);
      if (key !== restrictedKey) {
        const nextSet = new Set(ids);
        for (const oldId of prevRestricted) {
          if (!nextSet.has(oldId)) {
            windows.revokePeerToken(oldId);
            host.netGateway.revokeToken(oldId);
            host.peer.gone(oldId);
            host.peer.failures.delete(oldId);
          }
        }
        prevRestricted = nextSet;
        restrictedKey = key;
        rpc.notify("restricted", { plugins: ids });
      }
    }
    if (host.isolated) {
      const ids = host.isolatedIds();
      const key = JSON.stringify(ids);
      if (key !== isolatedKey) {
        const nextSet = new Set(ids);
        for (const oldId of prevIsolated) {
          if (!nextSet.has(oldId)) {
            host.isolated.revokeToken(oldId);
            host.isolated.closeWindows(oldId);
            host.netGateway.revokeToken(oldId);
          }
        }
        prevIsolated = nextSet;
        isolatedKey = key;
        rpc.notify("isolated", { plugins: ids });
      }
    }
  };
  host.ctx.on("plugin-base/gate", syncRosters);
  host.ctx.on("loader/entry-init", syncRosters);
  host.ctx.on("loader/partial-dispose", syncRosters);
  return syncRosters;
}
