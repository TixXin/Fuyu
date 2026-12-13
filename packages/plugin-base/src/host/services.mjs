import { Context } from "cordis";
import { SERVICE_NAME, SERVICE_TIMEOUT_MS } from "../protocol.mjs";
import { MEMBER_NAME } from "../services.mjs";
import { runAs } from "./access.mjs";
import { pluginId } from "./clients.mjs";
import { kindOf } from "./gate.mjs";
import { fiberEntry, ownerOrHost } from "./owner.mjs";
import { clearAllInterest, dropSubscriber, interestIn, notifyInterest, publishToSubscribers, subscriberId, watchProviderInterest } from "./service-interest.mjs";
import { attachDevStack, isHostDevMode, jsonOrUndefined } from "./dev-stack.mjs";
import { SOURCE } from "./sources.mjs";

export function serviceError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data === undefined ? {} : { data }) });
}

const failure = (error, withStack = false) => {
  const hasCode = typeof error?.code === "string" && error.code;
  const data = attachDevStack(hasCode ? jsonOrUndefined(error.data) : undefined, error, withStack);
  return serviceError(hasCode ? error.code : "failed", String(error?.message ?? error), data);
};

function checkName(name) {
  if (typeof name !== "string" || !SERVICE_NAME.test(name)) throw serviceError("bad-params", `${String(name)} is not a service name like "timers/v1"`);
}

function checkDefinition(definition) {
  const ok = definition && typeof definition === "object" && definition.methods && typeof definition.methods === "object" && definition.events && typeof definition.events === "object";
  if (!ok) throw new TypeError("a service needs a definition from defineService()");
  checkName(definition.name);
}

export const eventKey = (name, event) => `service:${name}:${event}`;
const declared = (table, member) => typeof member === "string" && Object.hasOwn(table, member);

function undeclaredEvent(provider, event) {
  const name = provider.definition.name;
  return serviceError("no-event", `the provider of ${name} (${provider.plugin}) declares no event ${String(event)}, so this listener would never run`, { service: name, event: String(event), provider: provider.plugin });
}

function entryOptionsOf(ctx) {
  for (let fiber = ctx.fiber; fiber; ) {
    const entry = fiberEntry(fiber);
    if (entry) return entry.options ?? {};
    const parent = fiber.parent?.fiber;
    if (!parent || parent === fiber) break;
    fiber = parent;
  }
  return null;
}

const listOf = (value) => (Array.isArray(value) ? value.filter((item) => typeof item === "string") : []);

export class Services {
  constructor({ essential = [], onUse = null, activate = null, extend = null, onEmit = null, remote = null, dev = isHostDevMode() } = {}) {
    this.essential = new Set(essential);
    Object.assign(this, { onUse, activate, extend, onEmit, remote, dev: Boolean(dev), root: null, allowed: null, mayProvide: null, windows: null });
    this.interestWatchers = new Map();
    this.providers = new Map();
    this.builtins = new Map();
    this.yielded = new Map();
    this.interest = new Map();
    this.listening = new Map();
    this.watchers = new Set();
  }

  install(ctx) {
    const services = this;
    this.root = ctx;
    this.remote?.install?.(ctx);
    return ctx.reflect.accessor("services", {
      get() {
        const caller = this;
        return Object.freeze({
          provide: (definition, impl) => services.provide(caller, definition, impl),
          get: (definition) => services.get(caller, definition),
          list: () => services.list(),
        });
      },
    });
  }

  provideBuiltin(ctx, definition, impl) {
    checkDefinition(definition);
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
    checkDefinition(definition);
    const methods = {};
    for (const method of Object.keys(definition.methods)) {
      if (typeof impl?.[method] !== "function") throw new TypeError(`the provider of ${definition.name} has no method ${method}`);
      methods[method] = impl[method];
    }
    const options = entryOptionsOf(ctx);
    if (listOf(options?.disabledServices).includes(definition.name)) {
      return Object.freeze({ emit: () => false, dispose: () => Promise.resolve() });
    }
    const kind = options ? kindOf(options) : null;
    this.mayProvide?.(ctx, definition.name);
    if (kind === "third-party" && this.essential.has(definition.name)) {
      throw serviceError("reserved", `${definition.name} is provided by the app itself, and a third-party plugin cannot provide or replace it`, { service: definition.name });
    }
    const replaces = [...listOf(options?.replaces), ...listOf(options?.[SOURCE]?.declared?.replaces)];
    const replacing = kind === "third-party" && replaces.includes(definition.name);
    const provider = { definition, impl, methods, plugin: pluginId(ctx), ctx, kind, replacing, pending: new Set(), active: true, unprovide: null };
    const unregister = ctx.effect(() => {
      this.enter(provider);
      return () => this.leave(provider);
    }, `ctx.services.provide(${definition.name})`);
    return Object.freeze({
      emit: (event, data, targetPlugin) => this.emit(provider, event, data, targetPlugin),
      onInterest: (listener) => ctx.effect(() => this.watchInterest(provider, listener), `onInterest(${definition.name})`),
      dispose: () => Promise.resolve(unregister()).then(() => {}),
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
    if (yielding) {
      Promise.resolve(this.step(yielding, `yielded its service to ${provider.plugin}`)).catch((error) => yielding.ctx.logger("services").warn(error));
    }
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
    provider.unprovide = provider.ctx.provide(name, Object.freeze({ service: name }));
    this.providers.set(name, provider);
    this.checkListening(provider);
    this.interestChanged(name);
    this.changed();
  }

  checkListening(provider) {
    for (const { ctx, event } of this.listening.get(provider.definition.name) ?? []) {
      if (!declared(provider.definition.events, event)) ctx.logger("services").warn(undeclaredEvent(provider, event).message);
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
    checkDefinition(definition);
    this.allowed?.({ ctx }, definition.name);
    const caller = { plugin: pluginId(ctx) };
    const client = {};
    for (const method of Object.keys(definition.methods)) {
      client[method] = (params, options) => this.invoke(definition.name, method, params, caller, options);
    }
    client.on = (event, listener) => {
      if (!declared(definition.events, event)) throw serviceError("no-event", `${definition.name} declares no event ${String(event)}`);
      this.allowed?.({ ctx, event }, definition.name);
      this.onUse?.(caller.plugin, definition.name, `on(${event})`);
      const provider = this.providers.get(definition.name) ?? this.builtins.get(definition.name);
      if (provider && !declared(provider.definition.events, event)) throw undeclaredEvent(provider, event);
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
      checkName(name);
    } catch (error) {
      return Promise.reject(error);
    }
    const provider = this.providers.get(name) ?? this.builtins.get(name);
    if (!provider) {
      const waking = options?.woken ? null : this.activate?.(name);
      if (waking) return waking.then(() => this.invoke(name, method, params, caller, { ...options, woken: true }));
      if (this.remote) return this.remote.remoteService(name, method, params, caller);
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
      const withStack = this.dev || entryOptionsOf(provider.ctx)?.source === "dev" || Boolean(caller?.plugin && this.root?.loader && [...this.root.loader.entries()].some((entry) => entry.options.id === caller.plugin && entry.options.source === "dev"));
      let result;
      try {
        result = runAs(provider.plugin === "host" ? null : provider.plugin, () => Reflect.apply(provider.methods[method], provider.impl, [params, Object.freeze({ ...caller, progress })]));
      } catch (error) {
        return call.fail(failure(error, withStack));
      }
      Promise.resolve(result).then(
        (value) => finish(resolve, value),
        (error) => call.fail(failure(error, withStack)),
      );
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
    if (!target) this.toWindows(name, event, data, owned?.plugin ?? null);
    void this.onEmit?.(name, event, target ?? owned?.plugin ?? null, toPlugin)?.catch?.((error) => this.root?.logger("activation").warn(error));
    return true;
  }

  toWindows(name, event, data, plugin = null) {
    publishToSubscribers(this.interest, this.windows, eventKey(name, event), name, event, data, (svc) => this.interestChanged(svc), plugin);
  }

  deliver(name, event, data, plugin = null) {
    if (typeof name !== "string" || typeof event !== "string" || !this.root) return false;
    this.root.emit(...(typeof plugin === "string" && plugin ? [{ [Context.filter]: ownerOrHost(plugin) }] : []), eventKey(name, event), data ?? null);
    return true;
  }

  attachWindows(windows) {
    this.windows = windows;
    return () => {
      if (this.windows === windows) this.windows = null;
      clearAllInterest(this.interest, (name) => this.interestChanged(name));
    };
  }

  windowCall(method, params, window, plugin, progress) {
    if (method === "service.call") return this.callFromWindow(params, window, plugin, progress);
    if (method === "service.on" && typeof params?.service === "string" && (plugin || window)) this.allowed?.({ plugin, window, event: params.event }, params.service);
    if (!params || typeof params !== "object") throw serviceError("bad-params", `${method} needs { service, event }`);
    checkName(params.service);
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
    if (!this.interest.has(key)) this.interest.set(key, new Set());
    this.interest.get(key).add(subscriber);
    this.interestChanged(params.service);
    return true;
  }

  dropSubscriber(subscriber) {
    dropSubscriber(this.interest, subscriber, (name) => this.interestChanged(name));
  }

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

  interestIn(name) {
    return interestIn(this.listening, this.interest, name);
  }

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
