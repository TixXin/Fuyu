import { performance } from "node:perf_hooks";

export const CALLS_PER_SECOND = 20;
const TEXT_MAX = 40;
const SUMMARY_MAX = 200;
const KEYS_MAX = 8;
const ITEMS_MAX = 3;
const DEPTH_MAX = 3;
const HIDDEN_SERVICES = new Set(["secrets/v1", "accounts/v1"]);
const HIDDEN_KEY = /pass(word)?|secret|token|cookie|credential|authorization|api[-_]?key|private[-_]?key/i;

function brief(value, depth, hide) {
  if (value === null || typeof value === "number" || typeof value === "boolean") return value;
  if (typeof value === "string") {
    if (hide) return `<${value.length} chars>`;
    return value.length > TEXT_MAX ? `${value.slice(0, TEXT_MAX)}…(${value.length} chars)` : value;
  }
  if (Array.isArray(value)) {
    if (depth >= DEPTH_MAX) return `[${value.length} items]`;
    const shown = value.slice(0, ITEMS_MAX).map((item) => brief(item, depth + 1, hide));
    return value.length > ITEMS_MAX ? [...shown, `…${value.length - ITEMS_MAX} more`] : shown;
  }
  if (typeof value === "object") {
    if (depth >= DEPTH_MAX) return "{…}";
    const keys = Object.keys(value);
    const out = Object.fromEntries(keys.slice(0, KEYS_MAX).map((key) => [key, brief(value[key], depth + 1, hide || HIDDEN_KEY.test(key))]));
    if (keys.length > KEYS_MAX) out["…"] = `${keys.length - KEYS_MAX} more`;
    return out;
  }
  return value === undefined ? null : `<${typeof value}>`;
}

export function summarize(service, params) {
  if (params === undefined) return undefined;
  const text = JSON.stringify(brief(params, 0, HIDDEN_SERVICES.has(service)));
  return text.length > SUMMARY_MAX ? `${text.slice(0, SUMMARY_MAX)}…` : text;
}

function callerLabel(caller, options) {
  if (options?.via === "console") return "console";
  if (typeof caller?.window === "string" && caller.window) return `window ${caller.window}`;
  return caller?.plugin ?? "host";
}

class Budget {
  constructor(limit, now) {
    this.limit = limit;
    this.now = now;
    this.slots = new Map();
  }

  take(id) {
    const second = Math.floor(this.now() / 1000);
    let slot = this.slots.get(id);
    if (!slot || slot.second !== second) this.slots.set(id, (slot = { second, used: 0, skipped: slot?.skipped ?? 0 }));
    if (slot.used >= this.limit) {
      slot.skipped += 1;
      return null;
    }
    slot.used += 1;
    const skipped = slot.skipped;
    slot.skipped = 0;
    return skipped;
  }
}

export function recordCalls(services, devLog, { limit = CALLS_PER_SECOND, now = Date.now } = {}) {
  const invoke = services.invoke;
  const budget = new Budget(limit, now);
  const record = (target, base, from) => {
    const skipped = budget.take(target);
    if (skipped === null) return;
    devLog.write(target, { ...base, ...(from ? { from } : {}), ...(skipped > 0 ? { skipped } : {}) });
  };
  services.invoke = function (name, method, params, caller, options) {
    const start = performance.now();
    const result = invoke.call(this, name, method, params, caller, options);
    if (options?.woken) return result;
    const dev = devLog.devIds();
    if (dev.length === 0) return result;
    const label = callerLabel(caller, options);
    const own = dev.includes(caller?.plugin) ? caller.plugin : null;
    const settle = (error) => {
      const provider = (this.providers.get(name) ?? this.builtins.get(name))?.plugin ?? null;
      const served = provider && provider !== own && dev.includes(provider) ? provider : null;
      if (!own && !served) return;
      const ms = Math.round((performance.now() - start) * 10) / 10;
      const base = { kind: "call", level: error ? "warn" : "debug", service: name, method: String(method), ms, ok: !error, params: summarize(name, params) };
      if (error) Object.assign(base, { code: typeof error?.code === "string" ? error.code : "failed", error: String(error?.message ?? error) });
      if (own) record(own, base, label === own ? null : label);
      if (served) record(served, base, label);
    };
    result.then(
      () => settle(null),
      (error) => settle(error),
    );
    return result;
  };
  return () => {
    services.invoke = invoke;
  };
}
