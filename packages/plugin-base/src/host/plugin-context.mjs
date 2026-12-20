import { Entry } from "@cordisjs/loader";
import { Context, symbols } from "cordis";
import { entryOf } from "./owner.mjs";
import { serviceError } from "./services.mjs";
import { SOURCE } from "./sources-key.mjs";
import { INTERNAL } from "./status.mjs";

const ENTRY_SYM = Symbol.for("cordis.entry");
const HIDDEN_PROPS = new Set([
  "loader",
  "registry",
  "events",
  "fiber",
  "root",
  "std",
  "std:fs",
  Context.root,
  ENTRY_SYM,
  symbols.shadow,
  symbols.original,
  symbols.caller,
  symbols.receiver,
  symbols.tracker,
]);
const RESERVED_PROVIDES = new Set([
  "rust",
  "loader",
  "registry",
  "events",
  "reflect",
  "fiber",
  "services",
  "clients",
  "commands",
  "windows",
  "island",
  "http",
  "config",
  "storage",
  "lifecycle",
  "locale",
  "secrets",
  "accounts",
  "biometrics",
  "extensions",
  "activities",
  "settings",
  "tray",
  "mcp",
  "uri",
  "process",
  "sound",
  "intents",
  "std",
  "std:fs",
]);
const EVENT_METHODS = new Set(["on", "once", "off", "emit", "bail", "serial", "parallel"]);
const TRACEABLE_HIDDEN = new Set(["ctx", symbols.original, symbols.caller, symbols.shadow, symbols.receiver, symbols.tracker, ENTRY_SYM]);
const wrappedContexts = new WeakMap();
const wrappedTraceables = new WeakMap();
const GeneratorFunction = function* () {}.constructor;
const AsyncGeneratorFunction = async function* () {}.constructor;

function isConstructor(fn) {
  if (typeof fn !== "function" || !fn.prototype) return false;
  if (fn instanceof GeneratorFunction) return false;
  if (AsyncGeneratorFunction !== Function && fn instanceof AsyncGeneratorFunction) return false;
  return true;
}

function isInternalEventName(name) {
  return typeof name === "string" && (name.startsWith("internal/") || name.startsWith("loader/") || name.startsWith("plugin-base/"));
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
  const cached = wrappedTraceables.get(value);
  if (cached) return cached;
  let hasTracker = false;
  try {
    hasTracker = Boolean(value[symbols.original] || value[symbols.caller]);
  } catch {
    return value;
  }
  if (!hasTracker) return value;
  const proxy = new Proxy(value, {
    get(target, prop) {
      if (TRACEABLE_HIDDEN.has(prop)) return undefined;
      const member = Reflect.get(target, prop, target);
      return typeof member === "function" ? member.bind(target) : member;
    },
    has(target, prop) {
      if (TRACEABLE_HIDDEN.has(prop)) return false;
      return prop in target;
    },
    set(target, prop, next) {
      if (TRACEABLE_HIDDEN.has(prop)) return false;
      return Reflect.set(target, prop, next, target);
    },
    defineProperty(target, prop, desc) {
      if (TRACEABLE_HIDDEN.has(prop)) return false;
      return Reflect.defineProperty(target, prop, desc);
    },
    deleteProperty(target, prop) {
      if (TRACEABLE_HIDDEN.has(prop)) return false;
      return Reflect.deleteProperty(target, prop);
    },
  });
  wrappedTraceables.set(value, proxy);
  return proxy;
}

function wrapReflect(rawCtx) {
  return Object.freeze({
    provide(name, value, check) {
      if (RESERVED_PROVIDES.has(name)) {
        throw serviceError("forbidden", `cannot provide reserved host property "${String(name)}"`, { name });
      }
      return rawCtx.reflect.provide(name, value, check);
    },
  });
}

function wrapClients(rawCtx) {
  return Object.freeze({
    add: (window, url) => rawCtx.clients.add(window, url),
    handle: (method, handler) => rawCtx.clients.handle(method, handler),
    publish: (topic, data) => rawCtx.clients.publish(topic, data),
  });
}

function wrapLogger(rawCtx) {
  const logger = (name) => rawCtx.logger(name);
  for (const level of ["error", "info", "warn", "debug"]) {
    logger[level] = (...args) => rawCtx.logger[level](...args);
  }
  return Object.freeze(logger);
}

export function wrapPluginContext(rawCtx) {
  if (!rawCtx || typeof rawCtx !== "object") return rawCtx;
  const cached = wrappedContexts.get(rawCtx);
  if (cached) return cached;
  const reflectFacade = wrapReflect(rawCtx);
  let clientsFacade = null;
  const loggerFacade = wrapLogger(rawCtx);
  const target = Object.create(Context.prototype);
  const proxy = new Proxy(target, {
    get(_t, prop) {
      if (HIDDEN_PROPS.has(prop)) return undefined;
      if (prop === Context.is) return true;
      if (prop === "reflect") return reflectFacade;
      if (prop === "clients") {
        clientsFacade ??= wrapClients(rawCtx);
        return clientsFacade;
      }
      if (prop === "logger") return loggerFacade;
      if (EVENT_METHODS.has(prop)) {
        return (...args) => {
          const eventName = typeof args[0] === "object" && args[0] !== null ? args[1] : args[0];
          if (isInternalEventName(eventName)) {
            throw serviceError("forbidden", `cannot access internal host event "${eventName}"`, { event: eventName });
          }
          return rawCtx[prop](...args);
        };
      }
      if (prop === "provide") {
        return (name, value) => {
          if (RESERVED_PROVIDES.has(name)) {
            throw serviceError("forbidden", `cannot provide reserved host property "${String(name)}"`, { name });
          }
          return rawCtx.provide(name, value);
        };
      }
      if (prop === "inject") {
        return (deps, callback) => {
          const next = typeof callback === "function" ? (inner) => callback(wrapPluginContext(inner)) : callback;
          return wrapFiberHandle(rawCtx.inject(deps, next));
        };
      }
      if (prop === "use" || prop === "plugin") {
        return (component, config, options) => wrapFiberHandle(rawCtx[prop](component, config, options));
      }
      if (prop === "extend" || prop === "isolate" || prop === "intercept") {
        return (...args) => wrapPluginContext(rawCtx[prop](...args));
      }
      if (prop === "effect") {
        return (...args) => rawCtx.effect(...args);
      }
      const value = Reflect.get(rawCtx, prop, rawCtx);
      if (typeof value === "function") return value.bind(rawCtx);
      return wrapTraceable(value);
    },
    has(_t, prop) {
      if (HIDDEN_PROPS.has(prop)) return false;
      return prop in rawCtx;
    },
    set(_t, prop, value) {
      if (HIDDEN_PROPS.has(prop) || RESERVED_PROVIDES.has(prop)) return false;
      return Reflect.set(rawCtx, prop, value, rawCtx);
    },
    defineProperty(_t, prop, desc) {
      if (HIDDEN_PROPS.has(prop) || RESERVED_PROVIDES.has(prop)) return false;
      return Reflect.defineProperty(rawCtx, prop, desc);
    },
    deleteProperty(_t, prop) {
      if (HIDDEN_PROPS.has(prop) || RESERVED_PROVIDES.has(prop)) return false;
      return Reflect.deleteProperty(rawCtx, prop);
    },
  });
  wrappedContexts.set(rawCtx, proxy);
  return proxy;
}

export function isPrivilegedHostEntry(entry) {
  if (!entry?.options) return true;
  if (INTERNAL.has(entry.options.name)) return true;
  return entry.options[SOURCE]?.source === "builtin";
}

export function installPluginContextIsolation(ctx) {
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
