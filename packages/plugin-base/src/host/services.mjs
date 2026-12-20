import { Context } from "cordis";
import { SERVICE_TIMEOUT_MS } from "../protocol.mjs";
import { MEMBER_NAME } from "../services.mjs";
import { runAs } from "./access.mjs";
import { pluginId } from "./clients.mjs";
import { isHostDevMode } from "./dev-stack.mjs";
import { kindOf } from "./gate.mjs";
import { ownerOrHost } from "./owner.mjs";
import {
  checkServiceDefinition, checkServiceName, clearWindowInterest, dropSubscriber, entryOptionsOfCtx, interestIn,
  notifyInterest, publishToSubscribers, serviceError, subscriberId, undeclaredServiceEvent, watchProviderInterest, wrapServiceFailure,
} from "./service-interest.mjs";
import { SOURCE } from "./sources.mjs";

export { serviceError };
export const eventKey = (name, event) => `service:${name}:${event}`;
const declared = (table, member) => typeof member === "string" && Object.hasOwn(table, member);
const listOf = (value) => (Array.isArray(value) ? value.filter((item) => typeof item === "string") : []);

export class Services {
  constructor({ essential = [], onUse = null, activate = null, extend = null, onEmit = null, remote = null, dev = isHostDevMode() } = {}) {
    this.essential = new Set(essential);
    Object.assign(this, {
      onUse, activate, extend, onEmit, remote, dev: Boolean(dev), root: null, allowed: null, mayProvide: null, windows: null,
      interestWatchers: new Map(), providers: new Map(), builtins: new Map(), yielded: new Map(),
      interest: new Map(), remoteInterest: new Map(), internalPeers: new Set(), listening: new Map(), watchers: new Set(),
    });
  }

  install(ctx) {
    const services = this;
    this.root = ctx;
    this.remote?.install?.(ctx);
    return ctx.reflect.accessor("services", {
      get() {
        const caller = this;
        return Object.freeze({ provide: (d, i) => services.provide(caller, d, i), get: (d) => services.get(caller, d), list: () => services.list() });
      },
    });
  }

  provideBuiltin(ctx, definition, impl) {
    checkServiceDefinition(definition);
    const methods = {};
    for (const method of Object.keys(definition.methods)) {
      if (typeof impl?.[method] !== "function") throw new TypeError(`the provider of ${definition.name} has no method ${method}`);
      methods[method] = impl[method];
    }
    const provider = { definition, impl, methods, plugin: "host", ctx, pending: new Set(), active: true };
    const handle = {
      emit: (event, data, targetPlugin) => this.emit(provider, event, data, targetPlugin),
      emitOwn: (event, data, plugin) => this.emit(provider, event, data, null, { plugin, filter: ownerOrHost(plugin) }),
      onInterest: (listener) => this.watchInterest(provider, listener),
      dispose: () => Promise.all([unregister(), unprovide()]).then(() => {}),
    };
    const unprovide = ctx.provide(definition.name, Object.freeze({ service: definition.name }));
    const unregister = ctx.effect(() => {
      this.builtins.set(definition.name, provider);
      this.checkListening(provider);
      this.interestChanged(definition.name);
      return () => {
        provider.active = false;
        if (this.builtins.get(definition.name) === provider) this.builtins.delete(definition.name);
        this.interestChanged(definition.name);
        for (const call of [...provider.pending]) call.fail(serviceError("peer-gone", `the provider of ${definition.name} went away before ${call.method} answered`, { service: definition.name, method: call.method }));
      };
    }, `builtins.provide(${definition.name})`);
    return Object.freeze(handle);
  }

  provide(ctx, definition, impl) {
    checkServiceDefinition(definition);
    const methods = {};
    for (const method of Object.keys(definition.methods)) {
      if (typeof impl?.[method] !== "function") throw new TypeError(`the provider of ${definition.name} has no method ${method}`);
      methods[method] = impl[method];
    }
    const options = entryOptionsOfCtx(ctx);
    if (listOf(options?.disabledServices).includes(definition.name)) return Object.freeze({ emit: () => false, dispose: () => Promise.resolve() });
    const kind = options ? kindOf(options) : null;
    this.mayProvide?.(ctx, definition.name);
    if (kind === "third-party" && this.essential.has(definition.name)) {
      throw serviceError("reserved", `${definition.name} is provided by the app itself, and a third-party plugin cannot provide or replace it`, { service: definition.name });
    }
    const replaces = [...listOf(options?.replaces), ...listOf(options?.[SOURCE]?.declared?.replaces)];
    const replacing = kind === "third-party" && replaces.includes(definition.name);
    const provider = { definition, impl, methods, plugin: pluginId(ctx), ctx, kind, replacing, pending: new Set(), active: true, unprovide: null };
    const unregister = ctx.effect(() => {
      this.remote?.beforeLocalProvide?.(definition.name);
      this.enter(provider);
      this.remote?.onLocalProvide?.(provider);
      return () => {
        this.remote?.onLocalLeave?.(provider);
        return this.leave(provider);
      };
    }, `ctx.services.provide(${definition.name})`);
    const emitTo = (event, data, targetPlugin, owned) => {
      const res = this.emit(provider, event, data, targetPlugin, owned);
      if (res) this.remote?.onLocalEmit?.(provider.plugin, definition.name, event, data, targetPlugin ?? owned?.plugin);
      return res;
    };
    return Object.freeze({
      emit: (event, data, targetPlugin) => emitTo(event, data, targetPlugin),
      emitOwn: (event, data, owner) => emitTo(event, data, null, { plugin: owner, filter: ownerOrHost(owner) }),
      onInterest: (listener) => ctx.effect(() => this.watchInterest(provider, listener), `onInterest(${definition.name})`),
      dispose: () => Promise.resolve(unregister()).then(() => {}),
    });
  }

  provideProxy({ entry, plugin, replacing = false, definition, impl }) {
    checkServiceDefinition(definition);
    if (listOf(entry?.options?.disabledServices).includes(definition.name)) {
      return Object.freeze({ emit: () => false, onInterest: () => () => {}, dispose: () => Promise.resolve() });
    }
    if (this.essential.has(definition.name)) throw serviceError("reserved", `${definition.name} is provided by the app itself`, { service: definition.name });
    const methods = {};
    for (const method of Object.keys(definition.methods)) methods[method] = impl[method];
    const provider = { definition, impl, methods, plugin, ctx: this.root, entry, kind: "third-party", replacing, pending: new Set(), active: true, unprovide: null };
    this.enter(provider);
    let disposed = false;
    let offInterest = null;
    return Object.freeze({
      emit: (event, data, targetPlugin) => this.emit(provider, event, data, targetPlugin),
      onInterest: (listener) => ((offInterest = this.watchInterest(provider, listener)), offInterest),
      dispose: () => {
        if (disposed) return Promise.resolve();
        disposed = true;
        offInterest?.();
        return Promise.resolve(this.leave(provider)).then(() => {});
      },
    });
  }

  enter(provider) {
    const name = provider.definition.name;
    const current = this.providers.get(name);
    if (current?.replacing && provider.kind === "builtin") {
      this.yielded.set(name, provider);
      return;
    }
    const yielding = provider.replacing && current?.kind === "builtin" ? current : null;
    if (yielding) Promise.resolve(this.step(yielding, `yielded its service to ${provider.plugin}`)).catch((error) => yielding.ctx.logger("services").warn(error));
    try {
      this.attach(provider);
    } catch (error) {
      if (yielding) this.attach(yielding);
      throw error;
    }
    if (yielding) this.yielded.set(name, yielding);
  }

  attach(provider) {
    const name = provider.definition.name;
    provider.unprovide = provider.ctx.provide(name, Object.freeze({ service: name, owner: provider.plugin }));
    this.providers.set(name, provider);
    this.checkListening(provider);
    this.interestChanged(name);
    this.changed();
  }

  checkListening(provider) {
    for (const { ctx, event } of this.listening.get(provider.definition.name) ?? []) {
      if (!declared(provider.definition.events, event)) ctx.logger("services").warn(undeclaredServiceEvent(provider, event).message);
    }
  }

  step(provider, why) {
    const name = provider.definition.name;
    const unprovide = provider.unprovide;
    provider.unprovide = null;
    if (this.providers.get(name) === provider) {
      this.providers.delete(name);
      this.interestChanged(name);
    }
    for (const call of [...provider.pending]) call.fail(serviceError("peer-gone", `the provider of ${name} ${why} before ${call.method} answered`, { service: name, method: call.method }));
    return unprovide?.();
  }

  leave(provider) {
    const name = provider.definition.name;
    provider.active = false;
    if (this.yielded.get(name) === provider) {
      this.yielded.delete(name);
      return undefined;
    }
    const current = this.providers.get(name) === provider;
    const task = this.step(provider, "went away");
    const waiting = current ? this.yielded.get(name) : null;
    if (waiting) {
      this.yielded.delete(name);
      try {
        if (waiting.active) this.attach(waiting);
      } catch (error) {
        waiting.ctx.logger("services").warn("%s could not take %s back: %s", waiting.plugin, name, error?.message ?? error);
      }
    }
    this.changed();
    return task;
  }

  get(ctx, definition) {
    checkServiceDefinition(definition);
    this.allowed?.({ ctx }, definition.name);
    const caller = { plugin: pluginId(ctx) };
    const client = {};
    for (const method of Object.keys(definition.methods)) client[method] = (params, options) => this.invoke(definition.name, method, params, caller, options);
    client.on = (event, listener) => {
      if (!declared(definition.events, event)) throw serviceError("no-event", `${definition.name} declares no event ${String(event)}`);
      this.allowed?.({ ctx, event }, definition.name);
      this.onUse?.(caller.plugin, definition.name, `on(${event})`);
      const provider = this.providers.get(definition.name) ?? this.builtins.get(definition.name);
      if (provider && !declared(provider.definition.events, event)) throw undeclaredServiceEvent(provider, event);
      return ctx.effect(() => {
        const off = ctx.on(eventKey(definition.name, event), listener);
        const unlisten = this.remote?.listen(definition.name, event, caller.plugin);
        const listening = { ctx, event };
        const all = this.listening.get(definition.name) ?? new Set();
        this.listening.set(definition.name, all.add(listening));
        this.interestChanged(definition.name);
        return () => {
          all.delete(listening);
          if (!all.size && this.listening.get(definition.name) === all) this.listening.delete(definition.name);
          off();
          unlisten?.();
          this.interestChanged(definition.name);
        };
      }, `ctx.services.get(${definition.name}).on(${event})`);
    };
    return Object.freeze(client);
  }

  invoke(name, method, params, caller, options = {}) {
    try {
      checkServiceName(name);
    } catch (error) {
      return Promise.reject(error);
    }
    const provider = this.providers.get(name) ?? this.builtins.get(name);
    if (!provider) {
      const waking = options?.woken ? null : this.activate?.(name);
      if (waking) return waking.then(() => this.invoke(name, method, params, caller, { ...options, woken: true }));
      if (this.remote) return (this.onUse?.(caller.plugin, name, method), this.remote.remoteService(name, method, params, caller, options));
      return Promise.reject(serviceError("not-ready", `the service ${name} has no provider right now`, { service: name }));
    }
    if (!declared(provider.definition.methods, method)) return Promise.reject(serviceError("no-method", `${name} declares no method ${String(method)}`, { service: name }));
    const extending = options?.extended ? null : this.extend?.(name);
    if (extending) return extending.then(() => this.invoke(name, method, params, caller, { ...options, extended: true }));
    this.onUse?.(caller.plugin, name, method);
    const declaredMs = provider.definition.methods[method].timeoutMs ?? SERVICE_TIMEOUT_MS;
    const askedMs = Number.isInteger(options?.timeoutMs) && options.timeoutMs > 0 ? options.timeoutMs : Infinity;
    const limit = Math.min(declaredMs, askedMs);
    const streams = provider.definition.methods[method].progress === true && typeof options?.onProgress === "function";
    return new Promise((resolve, reject) => {
      let timer = null;
      const call = { method };
      const finish = (settle, value) => {
        if (!provider.pending.delete(call)) return;
        clearTimeout(timer);
        settle(value);
      };
      call.fail = (error) => finish(reject, error);
      provider.pending.add(call);
      timer = setTimeout(() => call.fail(serviceError("timeout", `${name} ${method} did not answer within ${limit} ms`, { service: name, method, timeoutMs: limit })), limit);
      timer.unref?.();
      const progress = (chunk) => {
        if (streams && provider.pending.has(call)) options.onProgress(chunk);
      };
      const pOpts = provider.entry?.options ?? entryOptionsOfCtx(provider.ctx);
      const withStack = this.dev || pOpts?.source === "dev" || Boolean(caller?.plugin && this.root?.loader && [...this.root.loader.entries()].some((entry) => entry.options.id === caller.plugin && entry.options.source === "dev"));
      let result;
      try {
        result = runAs(provider.plugin === "host" ? null : provider.plugin, () => Reflect.apply(provider.methods[method], provider.impl, [params, Object.freeze({ ...caller, progress })]));
      } catch (error) {
        return call.fail(wrapServiceFailure(error, withStack));
      }
      Promise.resolve(result).then((value) => finish(resolve, value), (error) => call.fail(wrapServiceFailure(error, withStack)));
    });
  }

  emit(provider, event, data, targetPlugin, owned = null) {
    const name = provider.definition.name;
    if (!declared(provider.definition.events, event)) throw serviceError("no-event", `${name} declares no event ${String(event)}`);
    const current = this.providers.get(name) ?? this.builtins.get(name);
    if (!provider.active || current !== provider) return false;
    const target = typeof targetPlugin === "string" && targetPlugin ? targetPlugin : null;
    const toPlugin = (plugin) => this.root.emit({ [Context.filter]: (ctx) => pluginId(ctx) === plugin }, eventKey(name, event), data);
    if (target) toPlugin(target);
    else if (owned) this.root.emit({ [Context.filter]: owned.filter }, eventKey(name, event), data);
    else provider.ctx.emit(eventKey(name, event), data);
    if (target) this.toWindows(name, event, data, target, true, this.builtins.get(name) !== provider);
    else this.toWindows(name, event, data, owned?.plugin ?? null, false, true);
    void this.onEmit?.(name, event, target ?? owned?.plugin ?? null, toPlugin)?.catch?.((error) => this.root?.logger("activation").warn(error));
    return true;
  }

  toWindows(name, event, data, plugin = null, onlyPlugin = false, includeWindows = true) {
    publishToSubscribers(this.interest, includeWindows ? this.windows : null, this.internalPeers, eventKey(name, event), name, event, data, (svc) => this.interestChanged(svc), plugin, onlyPlugin);
  }

  deliver(name, event, data, plugin = null) {
    if (typeof name !== "string" || typeof event !== "string" || !this.root) return false;
    this.root.emit(...(typeof plugin === "string" && plugin ? [{ [Context.filter]: ownerOrHost(plugin) }] : []), eventKey(name, event), data ?? null);
    return true;
  }

  setRemoteInterest(name, events) {
    if (typeof name !== "string") return false;
    if (Array.isArray(events) && events.length > 0) this.remoteInterest.set(name, events);
    else this.remoteInterest.delete(name);
    this.interestChanged(name);
    return true;
  }

  attachInternalPeer(peer) {
    this.internalPeers.add(peer);
    return () => this.internalPeers.delete(peer);
  }

  attachWindows(windows) {
    this.windows = windows;
    return () => {
      if (this.windows === windows) this.windows = null;
      clearWindowInterest(this.interest, this.internalPeers, (name) => this.interestChanged(name));
    };
  }

  windowCall(method, params, window, plugin, progress) {
    if (method === "service.call") return this.callFromWindow(params, window, plugin, progress);
    if (method === "service.on" && typeof params?.service === "string" && (plugin || window)) this.allowed?.({ plugin, window, event: params.event }, params.service);
    if (!params || typeof params !== "object") throw serviceError("bad-params", `${method} needs { service, event }`);
    checkServiceName(params.service);
    if (typeof params.event !== "string" || !MEMBER_NAME.test(params.event)) throw serviceError("bad-params", `${method} needs the name of an event`);
    const key = eventKey(params.service, params.event);
    const subscriber = subscriberId(window, plugin);
    if (method === "service.off") {
      const wanted = this.interest.get(key);
      wanted?.delete(subscriber);
      if (wanted && !wanted.size) this.interest.delete(key);
      this.interestChanged(params.service);
      return true;
    }
    const provider = this.providers.get(params.service) ?? this.builtins.get(params.service);
    if (provider && !declared(provider.definition.events, params.event)) throw serviceError("no-event", `${params.service} declares no event ${params.event}`);
    if (plugin) this.onUse?.(plugin, params.service, `on(${params.event})`);
    if (!this.interest.has(key)) this.interest.set(key, new Set());
    this.interest.get(key).add(subscriber);
    this.interestChanged(params.service);
    return true;
  }

  dropSubscriber(subscriber) { dropSubscriber(this.interest, subscriber, (name) => this.interestChanged(name)); }

  async callFromWindow(params, window, plugin, progress) {
    if (!params || typeof params !== "object" || typeof params.method !== "string") throw serviceError("bad-params", "service.call needs { service, method, params }");
    const caller = typeof plugin === "string" && plugin ? { window, plugin } : { window };
    if (caller.plugin) this.allowed?.({ plugin: caller.plugin, window, method: params.method }, params.service);
    const streaming = params.progress === true && typeof progress === "function" ? { onProgress: progress } : undefined;
    const result = await this.invoke(params.service, params.method, params.params, caller, streaming);
    try {
      if (result !== undefined) JSON.stringify(result);
    } catch (error) {
      throw serviceError("bad-result", `${params.service} ${params.method} returned something that is not JSON: ${error.message}`);
    }
    return result ?? null;
  }

  isActiveProvider(provider) {
    const name = provider.definition.name;
    return Boolean(provider.active && (this.providers.get(name) ?? this.builtins.get(name)) === provider);
  }

  interestIn(name) { return interestIn(this.listening, this.interest, name, this.remoteInterest.get(name) ?? []); }

  watchInterest(provider, listener) {
    return watchProviderInterest(this.interestWatchers, (item) => this.isActiveProvider(item), (name) => this.interestIn(name), provider, listener);
  }

  interestChanged(name) {
    notifyInterest(this.interestWatchers, (item) => this.isActiveProvider(item), (svc) => this.interestIn(svc), name);
  }

  list() {
    return [...this.providers.values()]
      .map(({ definition, plugin }) => ({ name: definition.name, plugin, methods: Object.keys(definition.methods), events: Object.keys(definition.events) }))
      .sort((a, b) => a.name.localeCompare(b.name));
  }

  watch(listener) {
    this.watchers.add(listener);
    return () => this.watchers.delete(listener);
  }

  changed() {
    const list = this.list();
    for (const listener of this.watchers) listener(list);
  }
}
