import { Entry } from "@cordisjs/loader";
import { Context, symbols } from "cordis";
import { APP_SEAM_ACCESSORS } from "../app/protocol.mjs";
import { CTX_MEMBERS, EXTENSION_POINTS } from "../protocol.mjs";
import { runAs } from "./access.mjs";
import { installImportGuard } from "./import-guard.mjs";
import { entryOf } from "./owner.mjs";
import { bindFn, hasOwn, includes, reflectApply, reflectGet, setHas, startsWith, weakMapGet, weakMapSet, weakSetAdd, weakSetHas } from "./primordials.mjs";
import { serviceError } from "./service-interest.mjs";
import { SOURCE } from "./sources-key.mjs";
import { INTERNAL } from "./status.mjs";

const IS_CONTEXT = Symbol.for("cordis.is");
const PUBLIC_MEMBERS = new Set([
  ...CTX_MEMBERS,
  ...EXTENSION_POINTS,
  ...APP_SEAM_ACCESSORS,
  "dataDir",
  "services",
  "lifecycle",
  "rust",
  "setTimeout",
  "setInterval",
  "sleep",
]);
const RESERVED_PROVIDES = new Set([
  ...PUBLIC_MEMBERS,
  "loader",
  "registry",
  "events",
  "reflect",
  "fiber",
  "root",
  "runtime",
  "logger",
  "secrets",
  "accounts",
  "biometrics",
  "sound",
  "intents",
  "std",
  "std:fs",
]);
const KERNEL_MEMBERS = new Set([
  ...RESERVED_PROVIDES,
  "get",
  "set",
  "provide",
  "accessor",
  "mixin",
  "alias",
  "effect",
  "inject",
  "use",
  "plugin",
  "on",
  "once",
  "parallel",
  "emit",
  "serial",
  "bail",
  "waterfall",
  "extend",
  "isolate",
  "intercept",
]);
const EMITTERS = new Set(["emit", "parallel", "serial", "bail"]);
const TRACEABLE_HIDDEN = new Set(["ctx", "service", symbols.original, symbols.caller, symbols.shadow, symbols.receiver, symbols.tracker, Symbol.for("cordis.entry")]);
const wrappedContexts = new WeakMap();
const safeContexts = new WeakSet();
const wrappedTraceables = new WeakMap();
const wrappedOwnedByOwner = new Map();
const GeneratorFunction = function* () {}.constructor;
const AsyncGeneratorFunction = async function* () {}.constructor;

function isConstructor(fn) {
  if (typeof fn !== "function" || !fn.prototype) return false;
  if (fn instanceof GeneratorFunction) return false;
  if (AsyncGeneratorFunction !== Function && fn instanceof AsyncGeneratorFunction) return false;
  return true;
}

function forbidden(message, data) {
  return serviceError("forbidden", message, data);
}

function eventName(name) {
  if (typeof name === "symbol") return name;
  if (typeof name !== "string") throw forbidden("event names must be plain strings or symbols", { event: String(name) });
  if (startsWith(name, "internal/") || startsWith(name, "loader/") || startsWith(name, "plugin-base/") || startsWith(name, "service:")) {
    throw forbidden(`cannot access internal host event "${name}"`, { event: name });
  }
  return name;
}

function provideName(name) {
  if (typeof name !== "string" || !name) throw forbidden("service names must be plain strings", { name: String(name) });
  if (setHas(RESERVED_PROVIDES, name) || includes(name, "/")) {
    throw forbidden(`cannot provide reserved host property "${name}"`, { name });
  }
  return name;
}

function isRawContext(value) {
  try {
    return Boolean(value && value[IS_CONTEXT] === true && value.fiber);
  } catch {
    return false;
  }
}

const safeValue = (value) => (isRawContext(value) ? wrapPluginContext(value) : value);

function wrapListener(listener) {
  if (typeof listener !== "function") return listener;
  return function (...args) {
    const safeArgs = [];
    for (let index = 0; index < args.length; index += 1) safeArgs[index] = safeValue(args[index]);
    return reflectApply(listener, isRawContext(this) ? wrapPluginContext(this) : undefined, safeArgs);
  };
}

function wrapFiberHandle(fiber) {
  if (!fiber || typeof fiber !== "object") return fiber;
  const handle = { dispose: () => fiber.dispose?.() };
  if (typeof fiber.then === "function") {
    handle.then = (onFulfilled, onRejected) => fiber.then(onFulfilled, onRejected);
  }
  return Object.freeze(handle);
}

function wrapTraceable(value) {
  if ((typeof value !== "object" && typeof value !== "function") || value === null) return value;
  if (isRawContext(value)) return wrapPluginContext(value);
  const cached = weakMapGet(wrappedTraceables, value);
  if (cached) return cached;
  let hasTracker = false;
  try {
    hasTracker = Boolean(value[symbols.original] || value[symbols.caller] || value[symbols.tracker]);
  } catch {
    return value;
  }
  if (!hasTracker) return value;
  const proxy = new Proxy(value, {
    get(target, prop) {
      if (setHas(TRACEABLE_HIDDEN, prop)) return undefined;
      const member = reflectGet(target, prop, target);
      return typeof member === "function" ? bindFn(member, target) : safeValue(member);
    },
    has: (target, prop) => !setHas(TRACEABLE_HIDDEN, prop) && prop in target,
    set: () => false,
    defineProperty: () => false,
    deleteProperty: () => false,
  });
  weakMapSet(wrappedTraceables, value, proxy);
  return proxy;
}

const camel = (name) => name.replace(/[.-]([a-z])/g, (_, letter) => letter.toUpperCase());

function injected(rawCtx, prop) {
  let inject = null;
  try {
    inject = rawCtx.fiber?.inject ?? null;
  } catch {
    return false;
  }
  if (!inject || typeof inject !== "object") return false;
  for (const name of Object.keys(inject)) if (name === prop || camel(name) === prop) return true;
  return false;
}

function reachable(rawCtx, prop) {
  if (setHas(PUBLIC_MEMBERS, prop)) return true;
  if (setHas(KERNEL_MEMBERS, prop) || includes(prop, "/")) return false;
  return injected(rawCtx, prop) || pluginProvided(rawCtx, prop, false) !== null;
}

function wrapFunction(fn, thisArg) {
  return new Proxy(fn, {
    apply: (target, _this, args) => reflectApply(target, thisArg, args),
    get: (target, prop) => (setHas(TRACEABLE_HIDDEN, prop) ? undefined : safeValue(reflectGet(target, prop, target))),
    set: () => false,
    defineProperty: () => false,
    deleteProperty: () => false,
  });
}

function pluginProvided(rawCtx, name, strict) {
  if (includes(name, "/")) return null;
  let impl = null;
  try {
    impl = rawCtx.reflect._getImpl(name, strict) ?? null;
  } catch {
    return null;
  }
  if (!impl || isPrivilegedHostEntry(entryOf(impl.ctx))) return null;
  return impl;
}

function loggerFacade(rawCtx) {
  const levels = (target) => Object.freeze(Object.fromEntries(["error", "info", "warn", "debug"].map((level) => [level, (...args) => target[level](...args)])));
  const logger = (name) => levels(rawCtx.logger(name));
  Object.assign(logger, levels(rawCtx.logger));
  return Object.freeze(logger);
}

function contextMethods(rawCtx, proxyOf) {
  const reflect = Object.freeze({
    provide: (name, value, check) => rawCtx.reflect.provide(provideName(name), value, check),
  });
  const methods = {
    reflect,
    logger: loggerFacade(rawCtx),
    clients: null,
    get: (name) => (typeof name === "string" ? proxyOf()[name] : undefined),
    provide: (name, value) => rawCtx.provide(provideName(name), value),
    effect: (...args) => rawCtx.effect(...args),
    inject: (deps, callback) => {
      const next = typeof callback === "function" ? (inner) => callback(wrapPluginContext(inner)) : callback;
      return wrapFiberHandle(rawCtx.inject(deps, next));
    },
    plugin: (component, config, options) => wrapFiberHandle(rawCtx.plugin(component, config, options)),
    use: (component, config, options) => wrapFiberHandle(rawCtx.use(component, config, options)),
    on: (name, listener, options) => rawCtx.on(eventName(name), wrapListener(listener), options),
    once: (name, listener, options) => rawCtx.once(eventName(name), wrapListener(listener), options),
  };
  for (const method of EMITTERS) {
    methods[method] = (...args) => {
      if (args.length && (typeof args[0] === "object" || typeof args[0] === "function")) args.shift();
      const name = eventName(args.shift());
      return rawCtx[method](name, ...args);
    };
  }
  return methods;
}

function clientsFacade(rawCtx) {
  return Object.freeze({
    add: (window, url) => rawCtx.clients.add(window, url),
    handle: (method, handler) => rawCtx.clients.handle(method, handler),
    publish: (topic, data) => rawCtx.clients.publish(topic, data),
  });
}

function wrapOwnedValue(value, ownerId) {
  const safe = safeValue(value);
  if (!ownerId || ((typeof safe !== "object" && typeof safe !== "function") || safe === null)) return safe;
  if (weakSetHas(safeContexts, safe)) return safe;
  let cache = wrappedOwnedByOwner.get(ownerId);
  if (!cache) wrappedOwnedByOwner.set(ownerId, (cache = new WeakMap()));
  const hit = weakMapGet(cache, safe);
  if (hit) return hit;
  const proxy = new Proxy(safe, {
    apply: (target, thisArg, args) => runAs(ownerId, () => reflectApply(target, thisArg, args)),
    get(target, prop) {
      if (setHas(TRACEABLE_HIDDEN, prop)) return undefined;
      const member = reflectGet(target, prop, target);
      if (typeof member === "function") {
        return (...args) => runAs(ownerId, () => reflectApply(member, target, args));
      }
      return wrapOwnedValue(member, ownerId);
    },
  });
  weakMapSet(cache, safe, proxy);
  return proxy;
}

export function wrapPluginContext(rawCtx) {
  if (!rawCtx || typeof rawCtx !== "object" || weakSetHas(safeContexts, rawCtx)) return rawCtx;
  const cached = weakMapGet(wrappedContexts, rawCtx);
  if (cached) return cached;
  let proxy = null;
  const methods = contextMethods(rawCtx, () => proxy);
  const read = (prop) => {
    if (prop === IS_CONTEXT) return true;
    if (typeof prop !== "string") return undefined;
    if (prop === "clients") return (methods.clients ??= clientsFacade(rawCtx));
    if (hasOwn(methods, prop)) return methods[prop];
    if (!reachable(rawCtx, prop)) return undefined;
    const value = reflectGet(rawCtx, prop, rawCtx);
    const own = setHas(PUBLIC_MEMBERS, prop) ? null : pluginProvided(rawCtx, prop, true);
    if (own) return wrapOwnedValue(own.value, entryOf(own.ctx)?.options?.id ?? null);
    return typeof value === "function" ? wrapFunction(value, rawCtx) : wrapTraceable(value);
  };
  const known = (prop) => prop === IS_CONTEXT || (typeof prop === "string" && (hasOwn(methods, prop) || reachable(rawCtx, prop)));
  proxy = new Proxy(Object.create(Context.prototype), {
    get: (_target, prop) => read(prop),
    has: (_target, prop) => known(prop),
    set: () => false,
    defineProperty: () => false,
    deleteProperty: () => false,
  });
  weakMapSet(wrappedContexts, rawCtx, proxy);
  weakSetAdd(safeContexts, proxy);
  return proxy;
}

export function isPrivilegedHostEntry(entry) {
  if (!entry?.options) return true;
  if (setHas(INTERNAL, entry.options.name)) return true;
  return entry.options[SOURCE]?.source === "builtin";
}

export function installPluginContextIsolation(ctx) {
  installImportGuard();
  return ctx.on("internal/plugin", (fiber) => {
    if (!fiber.uid || !fiber.runtime || fiber._runner.isolated || Entry.isOuter(fiber)) return;
    const entry = entryOf(fiber.ctx);
    if (!entry || isPrivilegedHostEntry(entry)) return;
    const runner = fiber._runner;
    runner.isolated = true;
    runner.execute = function () {
      const { callback } = this.runtime;
      const config = this._resolve(this.config);
      const safeCtx = wrapPluginContext(this.ctx);
      if (isConstructor(callback)) {
        const instance = new callback(safeCtx, config);
        for (const hook of instance?.[symbols.initHooks] ?? []) {
          hook();
        }
        return instance?.[symbols.init]?.();
      }
      return callback(safeCtx, config);
    };
  });
}
