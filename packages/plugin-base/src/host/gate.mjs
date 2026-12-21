import { satisfies } from "@fuyu/plugin-manifest";
import { RpcError } from "./rpc.mjs";
import { LAYERS, RESTRICTED_REASON, TIER, layerOf, workerDomainOf } from "./tiers.mjs";
import { SOURCE } from "./sources.mjs";

export { LAYERS, layerOf };
export const KINDS = ["essential", "builtin", "third-party"];
export const SAFE_MODES = Object.freeze({
  "third-party": Object.freeze(["essential", "foundation", "official"]),
  foundation: Object.freeze(["essential", "foundation"]),
  minimal: Object.freeze(["essential"]),
});
export const FAULT_LIMIT = { errors: 5, windowMs: 60_000 };
export const BISECT_REASON = "switched off for this run by the plugin bisect, which looks for the plugin behind a problem; it comes back when the bisect moves on or ends";

export function kindOf(options) {
  return KINDS.includes(options?.kind) ? options.kind : "third-party";
}

function text(error) {
  return String(error?.stack ?? error?.message ?? error).slice(0, 2000);
}

function bisectList(off) {
  if (!Array.isArray(off) || off.some((id) => typeof id !== "string" || !id)) {
    throw new RpcError("bad-params", "bisect needs { off: [...] }, the ids of the third-party plugins to switch off", { method: "bisect", field: "off" });
  }
  return [...new Set(off)];
}

function describeMissing({ id, range, found, off }) {
  if (off) return `${id} ${range} (switched off)`;
  return found ? `${id} ${range} (${found} is installed)` : `${id} ${range}`;
}

export class Gate {
  constructor({ safe = null, limit = FAULT_LIMIT, internal = new Set(), bisect = [], activation = null } = {}) {
    if (safe !== null && !Object.hasOwn(SAFE_MODES, safe)) throw new Error(`unknown safe mode ${safe}; use ${Object.keys(SAFE_MODES).join(", ")}`);
    this.safe = safe;
    this.limit = { ...FAULT_LIMIT, ...limit };
    this.internal = internal;
    this.blocked = new Map();
    this.faults = new Map();
    this.off = new Set(bisectList(bisect));
    this.seen = new WeakSet();
    this.told = new WeakMap();
    this.needing = new Set();
    this.enhancesKey = "";
    this.rechecking = null;
    this.activation = activation;
    this.moves = null;
    this.ctx = null;
  }

  install(ctx) {
    this.ctx = ctx;
    const soon = () => {
      const hasDeps = this.entries().some((entry) => {
        const meta = entry.options?.[SOURCE];
        return Object.keys(meta?.requires ?? {}).length > 0 || Object.keys(meta?.enhances ?? {}).length > 0;
      });
      if (!this.needing.size && !hasDeps) return;
      this.rechecking ??= setImmediate(() => {
        this.rechecking = null;
        this.recheck();
      });
    };
    const offDispose = ctx.on("loader/partial-dispose", soon);
    const offInit = ctx.on("loader/entry-init", (entry) => {
      const original = entry._blocked;
      entry._blocked = () => (this.verdict(entry) ? true : original.call(entry));
      const update = entry.update;
      entry.update = (...args) => Promise.resolve(update.apply(entry, args)).finally(soon);
      soon();
    });
    return () => {
      offDispose();
      offInit();
      if (this.rechecking) clearImmediate(this.rechecking);
      this.rechecking = null;
    };
  }

  verdict(entry) {
    const { id, name } = entry.options;
    if (this.internal.has(name)) return null;
    const rejected = entry.options[SOURCE]?.rejected;
    if (rejected) {
      if (this.told.get(entry) !== rejected) {
        this.told.set(entry, rejected);
        this.ctx?.logger("gate").warn(`${id} is not loaded: ${rejected.reason}`);
      }
      return { state: "failed", reason: rejected.reason, blocked: { by: "manifest", errors: rejected.errors } };
    }
    if (entry.options[TIER] === "restricted") return { state: "restricted", blocked: { by: "tier", tier: "restricted" }, reason: RESTRICTED_REASON };
    const blocked = this.blocked.get(id);
    if (blocked) return blocked;
    const layer = layerOf(entry.options);
    if (this.safe && !SAFE_MODES[this.safe].includes(layer)) {
      return { state: "safe-mode", blocked: { by: "safe-mode", mode: this.safe }, reason: `safe mode "${this.safe}" keeps only ${SAFE_MODES[this.safe].join(", ")} plugins; this one is ${layer}` };
    }
    if (this.off.has(id) && kindOf(entry.options) === "third-party") return { state: "bisect", blocked: { by: "bisect" }, reason: BISECT_REASON };
    const missing = this.missing(entry);
    if (missing.length) {
      this.needing.add(id);
      return { state: "waiting", blocked: { by: "requires", missing }, reason: `needs ${missing.map(describeMissing).join(", ")}` };
    }
    const dormant = this.activation?.verdict(entry) ?? null;
    if (dormant) return dormant;
    if (entry.options[TIER] === "worker") {
      const reason = workerDomainOf(entry.options) === "official"
        ? "runs in the shared official worker domain"
        : "runs in the third-party worker fault pool";
      return { state: "worker", blocked: { by: "tier", tier: "worker" }, reason };
    }
    if (entry.options[TIER] === "process") return { state: "process", blocked: { by: "tier", tier: "process" }, reason: 'declares fuyu.isolation "process", so it runs in a dedicated plugin process' };
    if (this.moves?.holds(entry)) return { state: "loading", blocked: { by: "tier", tier: "main" }, reason: "moves to the main plugin host once its copy in the worker pool has stopped" };
    return null;
  }

  missing(entry) {
    const requires = entry.options[SOURCE]?.requires;
    if (!requires || entry.options.disabled === true) return [];
    const all = this.entries();
    return Object.entries(requires).flatMap(([id, range]) => {
      const target = all.find((item) => item.options.id === id);
      const meta = target?.options[SOURCE];
      const found = meta && !meta.rejected && typeof meta.version === "string" ? meta.version : null;
      const off = target?.options.disabled === true;
      return target && !off && found && satisfies(found, range) ? [] : [{ id, range, found, off }];
    });
  }

  targetAvailable(target) {
    if (!target || target.options.disabled === true) return false;
    const { id, name } = target.options;
    if (this.internal.has(name)) return false;
    const meta = target.options[SOURCE];
    if (!meta || meta.rejected) return false;
    if (target.options[TIER] === "restricted") return false;
    if (this.blocked.has(id)) return false;
    if (this.safe && !SAFE_MODES[this.safe].includes(layerOf(target.options))) return false;
    if (this.off.has(id) && kindOf(target.options) === "third-party") return false;
    if (this.missing(target).length > 0) return false;
    const fiber = target.innerFiber ?? target.outerFiber;
    if (fiber && (fiber.state === 3 || fiber.state === 4)) return false;
    return true;
  }

  enhances(entry) {
    const declared = entry.options[SOURCE]?.enhances;
    if (!declared || typeof declared !== "object") return [];
    const pairs = Object.entries(declared);
    if (pairs.length === 0) return [];
    const all = this.entries();
    return pairs.map(([id, range]) => {
      const target = all.find((item) => item.options.id === id);
      const meta = target?.options[SOURCE];
      const found = meta && !meta.rejected && typeof meta.version === "string" ? meta.version : null;
      const off = target?.options.disabled === true;
      const active = Boolean(target && found && satisfies(found, range) && this.targetAvailable(target));
      return { id, range, found, off, active };
    });
  }

  dependents(targetId) {
    const required = [];
    const enhanced = [];
    for (const entry of this.entries()) {
      const id = entry.options.id;
      if (!id || id === targetId || this.internal.has(entry.options.name)) continue;
      const meta = entry.options[SOURCE];
      if (!meta || meta.rejected) continue;
      const enabled = entry.options.disabled !== true;
      if (meta.requires && Object.hasOwn(meta.requires, targetId)) {
        required.push({ id, range: meta.requires[targetId], enabled });
      }
      if (meta.enhances && Object.hasOwn(meta.enhances, targetId)) {
        enhanced.push({ id, range: meta.enhances[targetId], enabled });
      }
    }
    return { required, enhanced };
  }

  recheck() {
    let changed = false;
    const entries = this.entries();
    for (const entry of entries) {
      const id = entry.options.id;
      const needs = this.verdict(entry)?.blocked?.by === "requires";
      const running = Boolean((entry.innerFiber ?? entry.outerFiber)?.uid);
      if (needs) {
        if (running) {
          changed = true;
          this.dispose(entry);
        }
        continue;
      }
      if (!this.needing.delete(id)) continue;
      changed = true;
      if (!running && entry.options.disabled !== true && !this.verdict(entry)) {
        Promise.resolve(entry.update({}, false, true)).catch((error) => this.ctx.logger("gate").error(error));
      }
    }
    const nextEnhancesKey = JSON.stringify(
      entries
        .map((entry) => [entry.options.id, this.enhances(entry)])
        .filter(([, list]) => list.length > 0),
    );
    if (nextEnhancesKey !== this.enhancesKey) {
      this.enhancesKey = nextEnhancesKey;
      changed = true;
    }
    if (changed) this.ctx?.emit("plugin-base/gate", null);
  }

  record(id) {
    let record = this.faults.get(id);
    if (!record) this.faults.set(id, (record = { total: 0, recent: [], last: null }));
    return record;
  }

  report(id) {
    const record = this.faults.get(id);
    return { total: record?.total ?? 0, last: record?.last ?? null };
  }

  fault(id, error) {
    if (!id) return false;
    if (error !== null && typeof error === "object") {
      if (this.seen.has(error)) return false;
      this.seen.add(error);
    }
    if (this.blocked.has(id)) return false;
    const now = Date.now();
    const record = this.record(id);
    record.total += 1;
    record.last = { at: now, text: text(error) };
    record.recent = record.recent.filter((at) => now - at < this.limit.windowMs);
    record.recent.push(now);
    if (record.recent.length < this.limit.errors) return false;
    this.block(id, {
      state: "auto-disabled",
      at: now,
      blocked: { by: "errors", errors: record.recent.length, windowMs: this.limit.windowMs },
      reason: `${record.recent.length} errors within ${Math.round(this.limit.windowMs / 1000)} s; it stays off until the host restarts. Last error: ${record.last.text.split("\n")[0]}`,
    });
    return true;
  }

  entries() {
    return this.ctx?.loader ? [...this.ctx.loader.entries()] : [];
  }

  dispose(entry) {
    try {
      Promise.resolve(entry.dispose()).catch((error) => this.ctx.logger("gate").error(error));
    } catch (error) {
      this.ctx.logger("gate").error(error);
    }
  }

  block(id, verdict) {
    this.blocked.set(id, verdict);
    if (!this.ctx) return;
    const entry = this.entries().find((item) => item.options.id === id);
    setImmediate(() => {
      if (entry) this.dispose(entry);
      this.ctx.emit("plugin-base/gate", id);
    });
  }

  bisect(off) {
    const ids = bisectList(off);
    const entries = this.entries();
    const refused = entries
      .filter((entry) => ids.includes(entry.options.id) && (this.internal.has(entry.options.name) || kindOf(entry.options) !== "third-party"))
      .map((entry) => ({ id: entry.options.id, kind: this.internal.has(entry.options.name) ? "internal" : kindOf(entry.options) }));
    if (refused.length) {
      throw new RpcError("not-third-party", `only third-party plugins can be switched off for a bisect; ${refused.map(({ id, kind }) => `${id} is ${kind}`).join(", ")}`, { refused });
    }
    const before = this.off;
    this.off = new Set(ids);
    const held = entries.filter((entry) => this.off.has(entry.options.id) && !before.has(entry.options.id));
    const freed = entries.filter((entry) => before.has(entry.options.id) && !this.off.has(entry.options.id));
    if (this.ctx) {
      setImmediate(() => {
        held.forEach((entry) => this.dispose(entry));
        for (const entry of freed) {
          if (entry.outerFiber || entry.innerFiber?.uid || this.verdict(entry)) continue;
          Promise.resolve(entry.update({}, false, true)).catch((error) => this.ctx.logger("gate").error(error));
        }
        this.ctx.emit("plugin-base/gate", null);
      });
    }
    return { off: ids, unknown: ids.filter((id) => !entries.some((entry) => entry.options.id === id)) };
  }
}
