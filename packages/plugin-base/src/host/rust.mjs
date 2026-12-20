import { currentPlugin } from "./access.mjs";
import { freeze, mapGet, mapSet, setHas, weakMapGet, weakMapHas, weakMapSet } from "./primordials.mjs";
import { entryOf } from "./owner.mjs";
import { PEER_GONE, RpcError } from "./rpc.mjs";
import { SOURCE } from "./sources.mjs";
import { isPluginUnloading } from "./status.mjs";

export const RUST_TIMEOUT_MS = 120_000;
export const LEGACY_BUILTIN_RUST_CALLERS = Object.freeze([
  "actions",
  "agents",
  "ai-services",
  "calendar",
  "clipboard",
  "desktop-widgets",
  "device-events",
  "file-shelf",
  "messages",
  "music",
  "theme-market",
  "timer",
  "todos",
]);
const DEFAULT_ALLOW_SET = new Set(LEGACY_BUILTIN_RUST_CALLERS);
const FORBIDDEN = "forbidden";
const RUST_SOURCE = "builtin";
const NAME = /^[a-z][A-Za-z0-9-]*(\.[a-z][A-Za-z0-9-]*)*$/;

export function rustError(code, message, data) {
  return new RpcError(code, message, data);
}

function isRustIdentityAllowed(identity, allowBuiltins = DEFAULT_ALLOW_SET) {
  if (!identity || identity.source !== RUST_SOURCE) return false;
  if (identity.kind === "essential") return true;
  if (identity.kind !== "builtin" || typeof identity.id !== "string") return false;
  const set = allowBuiltins instanceof Set ? allowBuiltins : new Set(allowBuiltins ?? []);
  return setHas(set, identity.id);
}

export function isRustCallerAllowed(entry, allowBuiltins = DEFAULT_ALLOW_SET) {
  const options = entry?.options;
  if (!options) return false;
  return isRustIdentityAllowed(
    { id: options.id ?? null, kind: options.kind ?? null, source: options[SOURCE]?.source ?? null },
    allowBuiltins,
  );
}

function checkName(kind, name) {
  if (typeof name !== "string" || !NAME.test(name)) throw rustError("bad-params", `${String(name)} is not the name of a Rust ${kind}`);
}

function snapshotOptions(options) {
  if (!options || typeof options !== "object") return null;
  return freeze({
    id: typeof options.id === "string" ? options.id : null,
    kind: typeof options.kind === "string" ? options.kind : null,
    source: typeof options[SOURCE]?.source === "string" ? options[SOURCE].source : null,
  });
}

export class RustBridge {
  constructor(usage = null, { allowBuiltins = DEFAULT_ALLOW_SET } = {}) {
    this.rpc = null;
    this.usage = usage;
    this.allowBuiltins = allowBuiltins instanceof Set ? allowBuiltins : new Set(allowBuiltins ?? []);
    this.listeners = new Map();
    this.trustedEntries = new WeakMap();
    this.trustedById = new Map();
    this.tracking = false;
  }

  recordSnapshot(entry, options, force = false) {
    if (!entry || !options || typeof options !== "object") return;
    if (!force && weakMapHas(this.trustedEntries, entry)) return;
    const snap = snapshotOptions(options);
    if (!snap || !snap.id) return;
    weakMapSet(this.trustedEntries, entry, snap);
    mapSet(this.trustedById, snap.id, snap);
  }

  recordEntry(entry, force = false) {
    this.recordSnapshot(entry, entry?.options, force);
  }

  rustCaller(ctx) {
    const entry = entryOf(ctx);
    const active = currentPlugin();
    const ctxSnap = this.tracking ? (entry ? (weakMapGet(this.trustedEntries, entry) ?? null) : null) : snapshotOptions(entry?.options);
    if (!ctxSnap || !isRustIdentityAllowed(ctxSnap, this.allowBuiltins)) {
      return { plugin: active ?? ctxSnap?.id ?? entry?.options?.id ?? null, source: ctxSnap?.source ?? null, allowed: false };
    }
    if (active) {
      const activeSnap = mapGet(this.trustedById, active) ?? null;
      const ok = Boolean(active === ctxSnap.id && activeSnap && isRustIdentityAllowed(activeSnap, this.allowBuiltins));
      if (!ok) return { plugin: active, source: activeSnap?.source ?? null, allowed: false };
    }
    return { plugin: ctxSnap.id, source: ctxSnap.source, allowed: true };
  }

  checkCaller(ctx, what) {
    const caller = this.rustCaller(ctx);
    if (caller.allowed) return caller;
    const who = caller.plugin ? `${caller.plugin} (${caller.source ?? "no source"})` : "code outside any plugin";
    throw rustError(FORBIDDEN, `${what}: ctx.rust is reserved for essential kernel plugins; ${who} goes through services instead`, { plugin: caller.plugin, source: caller.source });
  }

  install(ctx) {
    const bridge = this;
    const offInit = ctx.on("loader/entry-init", (entry) => {
      bridge.tracking = true;
      bridge.recordEntry(entry);
      const originalUpdate = entry.update;
      entry.update = function (options, create, ...rest) {
        if (create && options && typeof options === "object") {
          bridge.recordSnapshot(entry, options);
        }
        return originalUpdate.call(this, options, create, ...rest);
      };
    });
    const unaccess = ctx.reflect.accessor("rust", {
      get() {
        const caller = this;
        return Object.freeze({
          call: (method, params, options) => bridge.call(caller, method, params, options),
          on: (event, listener) => bridge.on(caller, event, listener),
        });
      },
    });
    return () => {
      offInit();
      return unaccess();
    };
  }

  attach(rpc) {
    this.rpc = rpc;
    rpc.handle("event", (params) => this.deliver(params));
  }

  counts() {
    const result = {};
    for (const hooks of this.listeners.values()) {
      for (const hook of hooks) result[hook.owner] = (result[hook.owner] ?? 0) + 1;
    }
    return result;
  }

  deliver(params) {
    if (typeof params?.name !== "string" || !NAME.test(params.name)) return;
    const hooks = this.listeners.get(params.name);
    if (!hooks) return;
    const data = params.data ?? null;
    for (const hook of [...hooks]) {
      if (hook.removed) continue;
      try {
        hook.run(data);
      } catch (error) {
        hook.ctx.logger.error(error);
      }
    }
  }

  call(ctx, method, params, options = {}) {
    try {
      this.checkCaller(ctx, `ctx.rust.call(${String(method)})`);
      checkName("method", method);
    } catch (error) {
      return Promise.reject(error);
    }
    if (!this.rpc) return Promise.reject(rustError(PEER_GONE, `Rust is not connected, so ${method} cannot be called`, { method }));
    const timeoutMs = Number.isInteger(options?.timeoutMs) && options.timeoutMs > 0 ? Math.min(options.timeoutMs, RUST_TIMEOUT_MS) : RUST_TIMEOUT_MS;
    const unloading = isPluginUnloading(ctx);
    if (!unloading && ctx.fiber?.uid === null) {
      return Promise.reject(rustError("inactive", `the plugin stopped before calling Rust's ${method}`, { method }));
    }
    const controller = new AbortController();
    const stop = unloading
      ? null
      : ctx.effect(() => () => controller.abort(rustError("inactive", `the plugin stopped while waiting for Rust's ${method}`, { method })), `ctx.rust.call(${method})`);
    return this.rpc.call(method, params ?? null, { timeoutMs, onProgress: options?.onProgress, signal: controller.signal }).finally(() => void stop?.());
  }

  on(ctx, event, listener) {
    const caller = this.checkCaller(ctx, `ctx.rust.on(${String(event)})`);
    checkName("event", event);
    if (typeof listener !== "function") throw rustError("bad-params", `ctx.rust.on(${event}) needs a listener`);
    const owner = caller.plugin;
    const run = this.usage ? this.usage.wrap(owner, listener, `ctx.rust.on(${event})`) : listener;
    return ctx.effect(() => {
      const hook = { ctx, owner, run, removed: false };
      const hooks = this.listeners.get(event) ?? new Set();
      this.listeners.set(event, hooks.add(hook));
      return () => {
        hook.removed = true;
        hooks.delete(hook);
        if (!hooks.size && this.listeners.get(event) === hooks) this.listeners.delete(event);
      };
    }, `ctx.rust.on(${event})`);
  }
}
