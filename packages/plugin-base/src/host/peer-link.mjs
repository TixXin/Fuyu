import { AsyncResource } from "node:async_hooks";
import WebSocket from "ws";
import { PEER_ORIGIN, PEER_WINDOW, WINDOW_PROTOCOL } from "../protocol.mjs";
import { createHttpProxySender, withUnrestrictedNet } from "./net-guard.mjs";
import { installRemoteExtensions, invokeRemoteCallback } from "../app/host.mjs";
import { answerDevRequest } from "./dev-listening.mjs";
import { serviceError } from "./services.mjs";
import { SOURCE } from "./sources-key.mjs";
import { RESTRICTED_BLOCKED_SERVICE_SET, unavailableError } from "./tiers.mjs";

export { unavailableError };
export const PEER_TIMEOUT_MS = 30_000;

export class PeerLink {
  constructor({ port = 0, token, rpc = null, proxyPort = 0, host, timeoutMs = PEER_TIMEOUT_MS, mode = "restricted" }) {
    this.url = port ? `ws://127.0.0.1:${port}` : null;
    this.token = token;
    this.rpc = rpc;
    this.proxySender = proxyPort > 0 ? createHttpProxySender({ port: proxyPort, token }) : null;
    this.host = host ?? null;
    this.timeoutMs = timeoutMs;
    this.mode = mode;
    this.socket = null;
    this.pending = new Map();
    this.next = 0;
    this.listening = new Map();
    this.extensionHandlers = new Map();
    this.pendingProvides = new Set();
    this.ctx = null;
    this.remoteServices = [];
    this.remoteServiceTokens = new Map();
    this.localServices = new Set();
  }

  install(ctx) {
    this.ctx = ctx;
    const stopRemote = installRemoteExtensions(ctx, this, {
      allowDefine: this.mode !== "restricted",
      unavailableError,
    });
    const sync = () => this.syncRemoteServices();
    const offInit = ctx.on("loader/entry-init", sync);
    const offDispose = ctx.on("loader/partial-dispose", sync);
    this.syncRemoteServices();
    return () => {
      offInit();
      offDispose();
      for (const name of [...this.remoteServiceTokens.keys()]) this.dropRemoteServiceToken(name);
      stopRemote?.();
    };
  }

  setRemoteServices(list) {
    if (!Array.isArray(list)) return;
    this.remoteServices = list.filter((item) => typeof item === "string" && item);
    this.syncRemoteServices();
  }

  dropRemoteServiceToken(name) {
    const unprovide = this.remoteServiceTokens.get(name);
    if (!unprovide) return;
    this.remoteServiceTokens.delete(name);
    try {
      unprovide();
    } catch {}
  }

  declaredLocalServices() {
    const owned = new Set(this.localServices);
    for (const entry of this.ctx?.loader?.entries?.() ?? []) {
      if (entry.options?.disabled === true) continue;
      const meta = entry.options?.[SOURCE];
      const declared = [
        ...(meta?.declared?.provides ?? []),
        ...(meta?.provides ?? []),
        ...(meta?.declared?.replaces ?? []),
        ...(entry.options?.replaces ?? []),
      ];
      for (const svc of declared) {
        if (typeof svc === "string" && svc) owned.add(svc);
      }
    }
    return owned;
  }

  syncRemoteServices() {
    if (!this.ctx) return;
    const owned = this.declaredLocalServices();
    const providers = this.host?.serviceHub?.providers;
    const wanted = new Set(
      this.remoteServices.filter(
        (name) => !owned.has(name) && !(this.mode === "restricted" && RESTRICTED_BLOCKED_SERVICE_SET.has(name)),
      ),
    );
    for (const name of [...this.remoteServiceTokens.keys()]) {
      if (!wanted.has(name) || providers?.has(name)) this.dropRemoteServiceToken(name);
    }
    for (const name of wanted) {
      if (this.remoteServiceTokens.has(name) || providers?.has(name)) continue;
      this.remoteServiceTokens.set(name, this.ctx.provide(name, Object.freeze({ service: name, remote: true })));
    }
  }

  trackInit(promise) {
    const task = Promise.resolve(promise)
      .catch(() => null)
      .finally(() => this.pendingProvides.delete(task));
    this.pendingProvides.add(task);
  }

  async open() {
    if (this.rpc) {
      const pushMethod = this.mode === "process" ? "isolated.push" : "peer.push";
      this.rpc.handle(pushMethod, (params) => {
        this.event(params?.name, params?.data);
        return true;
      });
      return this;
    }
    return new Promise((resolve, reject) => {
      let settled = false;
      const finish = (fn, value) => {
        if (settled) return;
        settled = true;
        fn(value);
      };
      const socket = withUnrestrictedNet(() => new WebSocket(this.url, { origin: PEER_ORIGIN }));
      this.socket = socket;
      socket.once("open", () => withUnrestrictedNet(() => socket.send(JSON.stringify({ type: "hello", token: this.token, protocol: WINDOW_PROTOCOL, window: PEER_WINDOW }))));
      socket.once("error", (error) => finish(reject, error));
      socket.on("close", (code, reason) => {
        const text = String(reason ?? "");
        finish(reject, serviceError("peer-gone", `the main plugin host closed the connection before welcome (${code}${text ? `: ${text}` : ""})`, { closeCode: code, reason: text }));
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
        if (message.type === "welcome") finish(resolve, this);
        else if (message.type === "result") this.settle(message);
        else if (message.type === "event") this.event(message.name, message.data);
      });
    });
  }

  close() {
    this.socket?.close();
  }

  call(method, params) {
    if (this.rpc) {
      const rpcMethod = this.mode === "process" ? "isolated.call" : "peer.call";
      return this.rpc.call(rpcMethod, { method, params }, { timeoutMs: this.timeoutMs }).catch((err) => {
        throw Object.assign(new Error(err?.message ?? "rpc failed"), {
          code: typeof err?.code === "string" ? err.code : "failed",
          ...(err?.data === undefined ? {} : { data: err.data }),
        });
      });
    }
    if (this.socket?.readyState !== 1) return Promise.reject(serviceError("not-ready", "the main plugin host is not connected"));
    const id = ++this.next;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(serviceError("timeout", `the main plugin host did not answer ${method}`, { method }));
      }, this.timeoutMs);
      timer.unref?.();
      const boundResolve = AsyncResource.bind(resolve);
      const boundReject = AsyncResource.bind(reject);
      this.pending.set(id, {
        resolve: (value) => (clearTimeout(timer), boundResolve(value)),
        reject: (error) => (clearTimeout(timer), boundReject(error)),
      });
      withUnrestrictedNet(() => this.socket.send(JSON.stringify({ type: "call", id, method, params })));
    });
  }

  netFetch(req) {
    if (this.proxySender) return this.proxySender(req);
    if (this.rpc) {
      const rpcMethod = this.mode === "process" ? "isolated.net" : "peer.net";
      return this.rpc.call(rpcMethod, req, { timeoutMs: 60_000 }).catch((err) => {
        const data = err?.data && typeof err.data === "object" ? err.data : {};
        throw Object.assign(new Error(err?.message ?? "network request denied"), {
          code: typeof err?.code === "string" ? err.code : "network-gateway-unavailable",
          ...(data.host ? { host: data.host } : {}),
          ...(data.reason ? { reason: data.reason } : {}),
        });
      });
    }
    return this.call("net.fetch", req);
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

  beforeLocalProvide(name) {
    if (typeof name !== "string" || !name) return;
    this.localServices.add(name);
    this.dropRemoteServiceToken(name);
  }

  onLocalProvide(provider) {
    if (provider?.definition?.name && provider.plugin !== "host") {
      this.localServices.add(provider.definition.name);
      this.dropRemoteServiceToken(provider.definition.name);
    }
    if (this.mode !== "process" || !provider || provider.plugin === "host") return;
    const task = this.call("isolated.provide", {
      plugin: provider.plugin,
      replacing: Boolean(provider.replacing),
      definition: { name: provider.definition.name, methods: provider.definition.methods, events: provider.definition.events },
    })
      .catch(() => null)
      .finally(() => this.pendingProvides.delete(task));
    this.pendingProvides.add(task);
  }

  onLocalLeave(provider) {
    if (provider?.definition?.name && provider.plugin !== "host") {
      this.localServices.delete(provider.definition.name);
      this.syncRemoteServices();
    }
    if (this.mode !== "process" || !provider || provider.plugin === "host") return;
    void this.call("isolated.unprovide", { plugin: provider.plugin, service: provider.definition.name }).catch(() => null);
  }

  onLocalEmit(plugin, service, event, data, targetPlugin) {
    if (this.mode !== "process" || !plugin || plugin === "host") return;
    void this.call("isolated.emitService", { plugin, service, event, data: data ?? null, targetPlugin: targetPlugin ?? null }).catch(() => null);
  }

  event(name, data) {
    if (name === "peer.services" || name === "isolated.services") return (this.setRemoteServices(data?.services), true);
    if (name === "service") return this.host?.serviceHub?.deliver?.(data?.service, data?.event, data?.data, data?.plugin) ?? false;
    if (name === "isolated.interest") return this.host?.serviceHub?.setRemoteInterest?.(data?.service, data?.events) ?? false;
    if (name === "peer.request" || name === "isolated.request") void this.answer(data);
  }

  async answer(request) {
    let reply;
    try {
      const value = await this.handle(request);
      reply = { id: request.id, value: value === undefined ? null : value };
    } catch (error) {
      reply = { id: request.id, error: { code: error?.code ?? "failed", message: String(error?.message ?? error), ...(error?.data === undefined ? {} : { data: error.data }) } };
    }
    const resultMethod = this.mode === "process" ? "isolated.result" : "peer.result";
    await this.call(resultMethod, reply).catch(() => null);
  }

  handle(request) {
    if (!this.host) throw serviceError("not-ready", "the plugin host is not ready");
    if (request.kind === "plugin.call") return this.host.ctx.clients.call(request.plugin, request.method, request.params, request.window ?? "");
    if (request.kind === "client.wake") return this.host.wakeClient(request.plugin, request.window ?? "");
    if (request.kind === "command.run") {
      const ext = this.extensionHandlers.get(`${request.plugin}\0${request.command}`);
      if (ext) return invokeRemoteCallback(ext, request.args);
      return this.host.commands.run({ plugin: request.plugin, command: request.command, args: request.args });
    }
    if (request.kind === "command.view") return this.host.commands.views.view(request);
    if (request.kind === "command.action") return this.host.commands.views.action(request);
    if (request.kind === "command.closeView") return this.host.commands.views.closeView(request);
    if (request.kind === "service.invoke") {
      return this.host.serviceHub.invoke(request.service, request.method, request.params, request.caller ?? {});
    }
    if (request.kind === "lifecycle.capture") return this.host.lifecycle.capture(request.plugin, request.context);
    if (request.kind === "access") return this.host.access(request.plugin);
    if (request.kind === "dev.listening" || request.kind === "dev.emit") return answerDevRequest(this.host, request.kind, request);
    if (request.kind === "rpc.deliver") return this.rpcHandlers?.get(request.method)?.(request.params) ?? null;
    if (request.kind === "window.call") {
      for (const ext of this.host.extensions ?? []) {
        const handled = ext.windowCall?.(request.method, request.params, request.window, request.plugin);
        if (handled) return handled.value;
      }
      return null;
    }
    throw serviceError("no-method", `the plugin host does not answer ${String(request.kind)}`);
  }

  async report() {
    if (!this.host) return null;
    if (this.pendingProvides.size > 0) await Promise.all([...this.pendingProvides]);
    const stateMethod = this.mode === "process" ? "isolated.state" : "peer.state";
    return this.call(stateMethod, { plugins: this.host.status(), timers: this.host.timers() }).catch(() => null);
  }
}
