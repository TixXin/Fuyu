import WebSocket from "ws";
import { EXTENSIONS_BRIDGE_NAME, REMOTE_CALLBACK_PREFIX, assertPointName, normalizeContributionInput } from "../app/extensionsHelpers.mjs";
import { PEER_ORIGIN, PEER_WINDOW, WINDOW_PROTOCOL } from "../protocol.mjs";
import { pluginId } from "./clients.mjs";
import { entryOf, installInjectableAccessor } from "./owner.mjs";
import { subscriberId } from "./service-interest.mjs";
import { serviceError } from "./services.mjs";
import { SOURCE } from "./sources.mjs";

export const TIERS = ["all", "main", "restricted"];
export const TIER = Symbol.for("fuyu.plugin-tier");
export const PEER_TIMEOUT_MS = 30_000;
export const RESTRICTED_REASON = "installed by hand, so it runs in the restricted plugin host";
export const UNAVAILABLE = ["windows", "island", "settings", "activities", "mcp", "tray", "uri", "process"];

export function restrictedEntry(options) {
  if (options === null || typeof options !== "object") return false;
  if (options.trusted === true) return false;
  if (options.source === "manual") return options.verified !== true;
  if (options.source === "market") return options.unreviewed === true;
  return false;
}

export function withTier(entries, tier, onlyPlugin = null) {
  if (!Array.isArray(entries) || tier === "all") return entries;
  if (tier === "restricted") return entries.filter((options) => restrictedEntry(options) && (!onlyPlugin || options?.id === onlyPlugin));
  return entries.map((options) => (restrictedEntry(options) ? { ...options, [TIER]: "restricted" } : options));
}

export function unavailableError(name) {
  return serviceError("restricted", `a plugin installed by hand cannot use ctx.${name}; install it from the market or trust it on the plugins page`, { capability: name });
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
      this.statuses.delete(plugin);
      if (this.failures.get(plugin) === text) return;
      this.failures.set(plugin, text);
      this.changed();
      return;
    }
    if (this.failure === text) return;
    this.failure = text;
    this.changed();
  }

  attach(windows, restricted) {
    this.windows = windows;
    this.restricted = restricted;
  }

  isRestricted(plugin) {
    return typeof plugin === "string" && this.restricted().includes(plugin);
  }

  connected(plugin = null) {
    return Boolean(this.windows?.peerConnected(plugin));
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
      this.statuses.delete(scope);
      for (const [id, call] of this.pending) {
        if (call.plugin === scope) call.fail(serviceError("peer-gone", "the restricted plugin host went away", { request: id, plugin: scope }));
      }
      this.serviceHub?.dropSubscriber?.(subscriberId(PEER_WINDOW, scope));
      this.changed();
      return;
    }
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
      this.windows.publish("peer.request", { id, kind, ...payload }, { peer: true, ...(plugin ? { peerPlugin: plugin } : {}) });
    });
  }

  forPlugin(kind, plugin, payload) {
    return this.isRestricted(plugin) ? this.request(kind, { plugin, ...payload }) : null;
  }

  async call(method, params, serviceHub, peerInfo = null) {
    const scope = typeof peerInfo === "object" && peerInfo !== null ? (peerInfo.scope ?? null) : null;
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
      if (status.blocked?.by !== "tier") return status;
      const reported = this.statusOf(status.id);
      if (reported) return { ...reported, kind: status.kind, source: status.source };
      const failed = this.failures.get(status.id) ?? this.failure;
      if (failed) {
        return { ...status, state: "failed", tier: "restricted", error: failed, reason: failed };
      }
      return { ...status, state: "loading", tier: "restricted", reason: this.connected(status.id) ? RESTRICTED_REASON : "waiting for the restricted plugin host to start" };
    });
  }
}

export class PeerLink {
  constructor({ port, token, host, timeoutMs = PEER_TIMEOUT_MS }) {
    this.url = `ws://127.0.0.1:${port}`;
    this.token = token;
    this.host = host ?? null;
    this.timeoutMs = timeoutMs;
    this.socket = null;
    this.pending = new Map();
    this.next = 0;
    this.listening = new Map();
    this.extensionHandlers = new Map();
  }

  install(ctx) {
    const link = this;
    return installInjectableAccessor(ctx, "extensions", function () {
      const caller = this;
      return Object.freeze({
        define() {
          throw unavailableError("extensions.define");
        },
        contribute(pointName, input) {
          assertPointName(pointName, "ctx.extensions.contribute");
          const plugin = pluginId(caller);
          const declared = entryOf(caller)?.options?.[SOURCE]?.declared ?? null;
          const normalized = normalizeContributionInput(pointName, input, declared, false);
          let command = normalized.command;
          let handlerKey = null;
          if (normalized.handler) {
            command = `${REMOTE_CALLBACK_PREFIX}${pointName}:${normalized.id}`;
            handlerKey = `${plugin}\0${command}`;
            link.extensionHandlers.set(handlerKey, normalized.handler);
          }
          const remoteCall = link.remoteService(
            EXTENSIONS_BRIDGE_NAME,
            "contribute",
            { point: pointName, id: normalized.id, data: normalized.data, command, order: normalized.order },
            { plugin },
          );
          const dispose = caller.effect(() => () => {
            if (handlerKey) link.extensionHandlers.delete(handlerKey);
            void link.remoteService(EXTENSIONS_BRIDGE_NAME, "withdraw", { point: pointName, id: normalized.id }, { plugin }).catch(() => null);
          }, `ctx.extensions.contribute(${pointName}:${normalized.id})`);
          remoteCall.catch((error) => {
            if (handlerKey) link.extensionHandlers.delete(handlerKey);
            void dispose();
            caller.logger("extensions").warn(error);
          });
          return Object.assign(() => dispose(), { ready: remoteCall });
        },
        list: (pointName) => link.remoteService(EXTENSIONS_BRIDGE_NAME, "list", { point: pointName ?? null }, { plugin: pluginId(caller) }),
      });
    });
  }

  open() {
    return new Promise((resolve, reject) => {
      const socket = new WebSocket(this.url, { origin: PEER_ORIGIN });
      this.socket = socket;
      socket.once("open", () => socket.send(JSON.stringify({ type: "hello", token: this.token, protocol: WINDOW_PROTOCOL, window: PEER_WINDOW })));
      socket.once("error", reject);
      socket.on("close", () => {
        for (const call of this.pending.values()) call.reject(serviceError("peer-gone", "the main plugin host went away"));
        this.pending.clear();
        this.extensionHandlers.clear();
        this.onClose?.();
      });
      socket.on("message", (data) => {
        let message;
        try {
          message = JSON.parse(String(data));
        } catch {
          return;
        }
        if (message.type === "welcome") resolve(this);
        else if (message.type === "result") this.settle(message);
        else if (message.type === "event") this.event(message.name, message.data);
      });
    });
  }

  close() {
    this.socket?.close();
  }

  call(method, params) {
    if (this.socket?.readyState !== 1) return Promise.reject(serviceError("not-ready", "the main plugin host is not connected"));
    const id = ++this.next;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(serviceError("timeout", `the main plugin host did not answer ${method}`, { method }));
      }, this.timeoutMs);
      timer.unref?.();
      this.pending.set(id, {
        resolve: (value) => (clearTimeout(timer), resolve(value)),
        reject: (error) => (clearTimeout(timer), reject(error)),
      });
      this.socket.send(JSON.stringify({ type: "call", id, method, params }));
    });
  }

  settle(message) {
    const call = this.pending.get(message.id);
    if (!call) return;
    this.pending.delete(message.id);
    if (message.error) call.reject(Object.assign(new Error(message.error.message), { code: message.error.code, data: message.error.data }));
    else call.resolve(message.result);
  }

  remoteService(name, method, params, caller) {
    return this.call("service.call", { service: name, method, params: params ?? null, plugin: caller?.plugin ?? null });
  }

  listen(name, event, plugin = null) {
    const key = JSON.stringify([name, event, plugin]);
    const entry = this.listening.get(key) ?? { count: 0, on: null };
    this.listening.set(key, entry);
    entry.count += 1;
    entry.on ??= this.call("service.on", { service: name, event, plugin }).catch(() => void (entry.on = null));
    let released = false;
    return () => {
      if (released) return;
      released = true;
      entry.count -= 1;
      if (entry.count > 0 || this.listening.get(key) !== entry) return;
      this.listening.delete(key);
      void this.call("service.off", { service: name, event, plugin }).catch(() => null);
    };
  }

  event(name, data) {
    if (name === "service") return this.host?.serviceHub?.deliver?.(data?.service, data?.event, data?.data, data?.plugin) ?? false;
    if (name === "peer.request") void this.answer(data);
  }

  async answer(request) {
    let reply;
    try {
      const value = await this.handle(request);
      reply = { id: request.id, value: value === undefined ? null : value };
    } catch (error) {
      reply = { id: request.id, error: { code: error?.code ?? "failed", message: String(error?.message ?? error), ...(error?.data === undefined ? {} : { data: error.data }) } };
    }
    await this.call("peer.result", reply).catch(() => null);
  }

  handle(request) {
    if (!this.host) throw serviceError("not-ready", "the restricted plugin host is not ready");
    if (request.kind === "plugin.call") return this.host.ctx.clients.call(request.plugin, request.method, request.params, request.window ?? "");
    if (request.kind === "client.wake") return this.host.wakeClient(request.plugin, request.window ?? "");
    if (request.kind === "command.run") {
      const ext = this.extensionHandlers.get(`${request.plugin}\0${request.command}`);
      if (ext) return ext(request.args);
      return this.host.commands.run({ plugin: request.plugin, command: request.command, args: request.args });
    }
    if (request.kind === "command.view") return this.host.commands.views.view(request);
    if (request.kind === "command.action") return this.host.commands.views.action(request);
    if (request.kind === "command.closeView") return this.host.commands.views.closeView(request);
    if (request.kind === "access") return this.host.access(request.plugin);
    throw serviceError("no-method", `the restricted plugin host does not answer ${String(request.kind)}`);
  }

  report() {
    if (!this.host) return Promise.resolve(null);
    return this.call("peer.state", { plugins: this.host.status() }).catch(() => null);
  }
}
