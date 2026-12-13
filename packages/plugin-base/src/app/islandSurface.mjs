import { defineService } from "../services.mjs";
import { ownerOf } from "../host/owner.mjs";
import { serviceError } from "../host/services.mjs";
import { SOURCE } from "../host/sources.mjs";
import {
  SURFACE_SERVICE_NAME,
  checkSurfaceRestricted,
  isSurfaceObject,
  parseClearKinds,
  parseGlowInput,
  parseHoverCardInput,
  parseLineInput,
  parseProgressInput,
  parseRevealInput,
  surfaceFail,
  surfacePluginCaller,
} from "./islandSurfaceValidate.mjs";

const MIN_REVEAL_MS = 1_500;
export const ISLAND_SURFACE_DEBOUNCE_MS = 250;
export const ISLAND_SURFACE_REVEAL_COOLDOWN_MS = 30_000;
export const ISLAND_SURFACE_RATE_WINDOW_MS = 10_000;
export const ISLAND_SURFACE_RATE_MAX = 30;

const islandSurfaceDef = defineService(SURFACE_SERVICE_NAME, {
  methods: {
    setLine: true,
    setGlow: true,
    setProgress: true,
    setHoverCard: true,
    requestReveal: true,
    clear: true,
    snapshot: true,
    setPolicy: true,
  },
  events: {
    changed: true,
  },
});

function clonePluginState(plugin, entry) {
  return {
    plugin,
    line: entry.line ? { ...entry.line } : null,
    glow: entry.glow ? { ...entry.glow } : null,
    progress: entry.progress ? { ...entry.progress } : null,
    hoverCard: entry.hoverCard
      ? {
          ...entry.hoverCard,
          ...(entry.hoverCard.action ? { action: { ...entry.hoverCard.action } } : {}),
          ...(entry.hoverCard.secondaryAction ? { secondaryAction: { ...entry.hoverCard.secondaryAction } } : {}),
        }
      : null,
    reveal: entry.reveal ? { ...entry.reveal } : null,
  };
}

function hasAnyContent(entry) {
  return Boolean(entry.line || entry.glow || entry.progress || entry.hoverCard || entry.reveal);
}

export class IslandSurface {
  constructor({
    services,
    now = Date.now,
    debounceMs = ISLAND_SURFACE_DEBOUNCE_MS,
    revealCooldownMs = ISLAND_SURFACE_REVEAL_COOLDOWN_MS,
    rateWindowMs = ISLAND_SURFACE_RATE_WINDOW_MS,
    rateMax = ISLAND_SURFACE_RATE_MAX,
    defaultReveal = true,
  } = {}) {
    this.services = services;
    this.now = now;
    this.debounceMs = debounceMs;
    this.revealCooldownMs = revealCooldownMs;
    this.rateWindowMs = rateWindowMs;
    this.rateMax = rateMax;
    this.ctx = null;
    this.handle = null;
    this.entries = new Map();
    this.watchedFibers = new WeakSet();
    this.policy = { allowReveal: true, defaultReveal: Boolean(defaultReveal), plugins: {} };
  }

  install(ctx) {
    this.ctx = ctx;
    this.handle = this.services.provideBuiltin(ctx, islandSurfaceDef, {
      setLine: (params, caller) => this.setLine(params, caller),
      setGlow: (params, caller) => this.setGlow(params, caller),
      setProgress: (params, caller) => this.setProgress(params, caller),
      setHoverCard: (params, caller) => this.setHoverCard(params, caller),
      requestReveal: (params, caller) => this.requestReveal(params, caller),
      clear: (params, caller) => this.clear(params, caller),
      snapshot: (_params, caller) => this.snapshot(caller),
      setPolicy: (params, caller) => this.setPolicy(params, caller),
    });
    const offStatus = ctx.on("internal/status", (fiber) => {
      if (fiber?.state !== 0) return;
      const id = ownerOf(fiber) ?? (typeof fiber?.runtime?.name === "string" ? fiber.runtime.name : null);
      if (id && this.entries.has(id)) this.release(id);
    });
    const offPartial = ctx.on("loader/partial-dispose", () => this.reapStopped());
    const offRemote = ctx.on("plugin-base/remote-plugin-gone", (plugin) => this.release(plugin));
    const offDispose = ctx.effect(() => () => this.releaseAll(), "island.surface");
    return () => {
      offStatus();
      offPartial();
      offRemote();
      void offDispose();
      void this.handle?.dispose();
    };
  }

  loaderEntryOf(plugin) {
    const entries = this.ctx?.loader?.entries?.();
    if (!entries) return null;
    for (const entry of entries) {
      if (entry.options?.id === plugin) return entry;
    }
    return null;
  }

  declaredOf(plugin) {
    return this.loaderEntryOf(plugin)?.options?.[SOURCE]?.declared ?? null;
  }

  watchPlugin(plugin) {
    const fiber = this.loaderEntryOf(plugin)?.innerFiber;
    if (!fiber || this.watchedFibers.has(fiber)) return;
    this.watchedFibers.add(fiber);
    fiber.ctx.effect(() => () => this.release(plugin), "island.surface.owner");
  }

  reapStopped() {
    const entries = this.ctx?.loader?.entries?.();
    if (!entries) return;
    const active = new Set();
    for (const entry of entries) {
      if (entry.innerFiber?.state === 2) active.add(entry.options?.id);
    }
    for (const plugin of [...this.entries.keys()]) {
      const loaderEntry = this.loaderEntryOf(plugin);
      if (loaderEntry && !active.has(plugin)) this.release(plugin);
    }
  }

  entryOf(plugin) {
    this.watchPlugin(plugin);
    let entry = this.entries.get(plugin);
    if (!entry) {
      entry = {
        plugin,
        line: null,
        glow: null,
        progress: null,
        hoverCard: null,
        reveal: null,
        lastRevealAt: -Infinity,
        writes: [],
        timers: { line: null, glow: null, reveal: null },
        emitTimer: null,
        lastEmitAt: -Infinity,
      };
      this.entries.set(plugin, entry);
    }
    return entry;
  }

  checkRateLimit(entry, method) {
    const at = this.now();
    const cutoff = at - this.rateWindowMs;
    while (entry.writes.length > 0 && entry.writes[0] <= cutoff) entry.writes.shift();
    if (entry.writes.length >= this.rateMax) {
      throw serviceError("rate-limited", `${SURFACE_SERVICE_NAME} ${method}: at most ${this.rateMax} updates per ${this.rateWindowMs} ms`, {
        service: SURFACE_SERVICE_NAME,
        retryAfterMs: Math.max(1, entry.writes[0] + this.rateWindowMs - at),
      });
    }
    entry.writes.push(at);
    return at;
  }

  clearTimer(entry, kind) {
    if (entry.timers[kind] !== null) {
      clearTimeout(entry.timers[kind]);
      entry.timers[kind] = null;
    }
  }

  scheduleExpiry(entry, kind, ttlMs) {
    this.clearTimer(entry, kind);
    if (ttlMs === null) return;
    const timer = setTimeout(() => {
      entry.timers[kind] = null;
      if (entry[kind] === null) return;
      entry[kind] = null;
      this.emitNow(entry);
    }, ttlMs);
    timer.unref?.();
    entry.timers[kind] = timer;
  }

  emitNow(entry) {
    if (entry?.emitTimer !== null && entry?.emitTimer !== undefined) {
      clearTimeout(entry.emitTimer);
      entry.emitTimer = null;
    }
    if (entry) entry.lastEmitAt = this.now();
    this.handle?.emit("changed", this.buildSnapshot());
  }

  scheduleEmit(entry, immediate = false) {
    if (immediate || this.debounceMs <= 0) {
      this.emitNow(entry);
      return;
    }
    const wait = entry.lastEmitAt + this.debounceMs - this.now();
    if (wait <= 0 && entry.emitTimer === null) {
      this.emitNow(entry);
      return;
    }
    if (entry.emitTimer !== null) return;
    const timer = setTimeout(() => {
      entry.emitTimer = null;
      this.emitNow(entry);
    }, Math.max(1, wait));
    timer.unref?.();
    entry.emitTimer = timer;
  }

  pruneExpired(at = this.now()) {
    for (const entry of this.entries.values()) {
      for (const kind of ["line", "glow", "reveal"]) {
        if (entry[kind]?.expiresAt !== null && entry[kind]?.expiresAt !== undefined && entry[kind].expiresAt <= at) {
          this.clearTimer(entry, kind);
          entry[kind] = null;
        }
      }
    }
  }

  buildSnapshot() {
    const at = this.now();
    this.pruneExpired(at);
    const plugins = [];
    for (const [plugin, entry] of this.entries) {
      if (hasAnyContent(entry)) plugins.push(clonePluginState(plugin, entry));
    }
    return { plugins, at };
  }

  setLine(params, caller) {
    const plugin = surfacePluginCaller("setLine", caller);
    const entry = this.entryOf(plugin);
    const at = this.checkRateLimit(entry, "setLine");
    const parsed = parseLineInput(params, this.declaredOf(plugin), at);
    entry.line = parsed.state;
    this.scheduleExpiry(entry, "line", parsed.ttlMs);
    this.scheduleEmit(entry);
    return { accepted: true, priority: parsed.state.priority, text: parsed.state.text, expiresAt: parsed.state.expiresAt };
  }

  setGlow(params, caller) {
    const plugin = surfacePluginCaller("setGlow", caller);
    const entry = this.entryOf(plugin);
    const at = this.checkRateLimit(entry, "setGlow");
    const parsed = parseGlowInput(params, at);
    entry.glow = parsed.state;
    this.scheduleExpiry(entry, "glow", parsed.ttlMs);
    this.scheduleEmit(entry);
    return {
      accepted: true,
      priority: parsed.state.priority,
      tone: parsed.state.tone,
      pulse: parsed.state.pulse,
      expiresAt: parsed.state.expiresAt,
    };
  }

  setProgress(params, caller) {
    const plugin = surfacePluginCaller("setProgress", caller);
    const entry = this.entryOf(plugin);
    const at = this.checkRateLimit(entry, "setProgress");
    entry.progress = parseProgressInput(params, at);
    this.scheduleEmit(entry);
    return { accepted: true };
  }

  setHoverCard(params, caller) {
    const plugin = surfacePluginCaller("setHoverCard", caller);
    const entry = this.entryOf(plugin);
    const at = this.checkRateLimit(entry, "setHoverCard");
    entry.hoverCard = parseHoverCardInput(params, this.declaredOf(plugin), at);
    this.scheduleEmit(entry);
    return { accepted: true };
  }

  revealAllowed(plugin) {
    if (!this.policy.allowReveal) return false;
    const override = this.policy.plugins?.[plugin];
    if (override && typeof override.reveal === "boolean") return override.reveal;
    return this.policy.defaultReveal;
  }

  requestReveal(params, caller) {
    const plugin = surfacePluginCaller("requestReveal", caller);
    const entry = this.entryOf(plugin);
    const at = this.checkRateLimit(entry, "requestReveal");
    const { reason, holdMs } = parseRevealInput(params);
    if (!this.revealAllowed(plugin)) return { accepted: false, reason: "disabled" };
    const elapsed = at - entry.lastRevealAt;
    if (elapsed < this.revealCooldownMs) {
      return { accepted: false, reason: "rate-limited", retryAfterMs: this.revealCooldownMs - elapsed };
    }
    const duration = Math.max(holdMs, MIN_REVEAL_MS);
    const expiresAt = at + duration;
    entry.lastRevealAt = at;
    entry.reveal = {
      ...(reason ? { reason } : {}),
      holdMs,
      holdUntil: holdMs > 0 ? at + holdMs : 0,
      requestedAt: at,
      expiresAt,
    };
    this.scheduleExpiry(entry, "reveal", duration);
    this.scheduleEmit(entry);
    return { accepted: true, holdMs, expiresAt };
  }

  clear(params, caller) {
    const plugin = surfacePluginCaller("clear", caller);
    const kinds = parseClearKinds(params);
    const entry = this.entries.get(plugin);
    if (!entry) return { cleared: true };
    let changed = false;
    for (const kind of kinds) {
      if (entry[kind] !== null) {
        entry[kind] = null;
        changed = true;
      }
      if (kind === "line" || kind === "glow" || kind === "reveal") this.clearTimer(entry, kind);
    }
    if (changed) this.scheduleEmit(entry, true);
    return { cleared: true };
  }

  snapshot(caller) {
    checkSurfaceRestricted("snapshot", caller);
    return this.buildSnapshot();
  }

  setPolicy(params, caller) {
    checkSurfaceRestricted("setPolicy", caller);
    if (typeof caller?.plugin === "string" && caller.plugin !== "") {
      throw serviceError("forbidden", `${SURFACE_SERVICE_NAME} setPolicy: only Fuyu's own windows may update surface policy`);
    }
    if (!isSurfaceObject(params)) throw surfaceFail("setPolicy", "params must be an object");
    const allowReveal = typeof params.allowReveal === "boolean" ? params.allowReveal : this.policy.allowReveal;
    const defaultReveal = typeof params.defaultReveal === "boolean" ? params.defaultReveal : this.policy.defaultReveal;
    const plugins = {};
    if (isSurfaceObject(params.plugins)) {
      for (const [id, pref] of Object.entries(params.plugins)) {
        if (!isSurfaceObject(pref)) continue;
        plugins[id] = {
          ...(typeof pref.surface === "boolean" ? { surface: pref.surface } : {}),
          ...(typeof pref.glow === "boolean" ? { glow: pref.glow } : {}),
          ...(typeof pref.reveal === "boolean" ? { reveal: pref.reveal } : {}),
        };
      }
    }
    this.policy = { allowReveal, defaultReveal, plugins };
    return { ok: true };
  }

  release(plugin) {
    const entry = this.entries.get(plugin);
    if (!entry) return;
    for (const kind of ["line", "glow", "reveal"]) this.clearTimer(entry, kind);
    if (entry.emitTimer !== null) {
      clearTimeout(entry.emitTimer);
      entry.emitTimer = null;
    }
    const hadContent = hasAnyContent(entry);
    this.entries.delete(plugin);
    if (hadContent) this.handle?.emit("changed", this.buildSnapshot());
  }

  releaseAll() {
    for (const entry of this.entries.values()) {
      for (const kind of ["line", "glow", "reveal"]) this.clearTimer(entry, kind);
      if (entry.emitTimer !== null) clearTimeout(entry.emitTimer);
    }
    this.entries.clear();
  }
}
