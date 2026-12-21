import {
  ISLAND_SURFACE_TINT_COOLDOWN_MS,
  setSurfaceBadge,
  setSurfaceSideRow,
  setSurfaceTint,
  setSurfaceTrail,
} from "./islandSurfaceAmbient.mjs";
import {
  reportSurfaceFeedback,
  requestSurfaceReveal,
  restoreSurfacePlugin,
  setSurfaceHold,
} from "./islandSurfaceAttention.mjs";
import {
  ATTENTION_DISMISS_DEMOTE_THRESHOLD,
  ATTENTION_MAX_PER_WINDOW,
  ATTENTION_WINDOW_MS,
  consumeAttentionQuota,
  createAttentionState,
} from "./islandSurfaceArbitration.mjs";
import {
  ISLAND_SURFACE_DEF,
  bindSurfaceLifecycle,
  buildSurfaceSnapshot,
  checkEntryRateLimit,
  checkSurfaceRestricted,
  checkSurfaceWindowOnly,
  clearAllEntryTimers,
  clearEntryTimer,
  createSurfaceEntry,
  findLoaderEntry,
  hasAnyContent,
  normalizePolicyInput,
  recordHoldEnded,
  resolveDeclaredMetadata,
  resolveSnapshotScope,
  syncPolicyDemotions,
} from "./islandSurfaceCommon.mjs";
import { reconcilePendingPageClaims } from "./islandSurfacePageOwnership.mjs";
import { ISLAND_SURFACE_VISUAL_GAP_MS, flushAllVisual, flushEntryVisual, gateVisualClear } from "./islandSurfaceVisualGate.mjs";
import {
  flashSurfaceWings,
  gateStatusClear,
  requestSurfacePage,
  setSurfaceStatus,
  showSurfaceBanner,
} from "./islandSurfaceInterrupts.mjs";
import { ISLAND_SURFACE_STATUS_CHANGE_COOLDOWN_MS, ISLAND_SURFACE_WINGS_COOLDOWN_MS } from "./islandSurfaceInterruptValidate.mjs";
import {
  MAX_HOLD_CONTINUOUS_MS,
  parseClearKinds,
  parseGlowInput,
  parseHoverCardInput,
  parseLineInput,
  parseProgressInput,
  surfacePluginCaller,
} from "./islandSurfaceValidate.mjs";

export const ISLAND_SURFACE_DEBOUNCE_MS = 250;
export const ISLAND_SURFACE_REVEAL_COOLDOWN_MS = 30_000;
export const ISLAND_SURFACE_HOLD_COOLDOWN_MS = 30_000;
export { ISLAND_SURFACE_TINT_COOLDOWN_MS };
export const ISLAND_SURFACE_DEFAULT_IDLE_TUCK_MS = 120_000;
export const ISLAND_SURFACE_MAX_HOLD_CONTINUOUS_MS = MAX_HOLD_CONTINUOUS_MS;
export const ISLAND_SURFACE_RATE_WINDOW_MS = 10_000;
export const ISLAND_SURFACE_RATE_MAX = 30;
export const ISLAND_SURFACE_ATTENTION_WINDOW_MS = ATTENTION_WINDOW_MS;
export const ISLAND_SURFACE_ATTENTION_MAX = ATTENTION_MAX_PER_WINDOW;
export const ISLAND_SURFACE_DISMISS_DEMOTE_THRESHOLD = ATTENTION_DISMISS_DEMOTE_THRESHOLD;

export class IslandSurface {
  constructor(options = {}) {
    this.services = options.services;
    this.now = options.now ?? Date.now;
    this.debounceMs = options.debounceMs ?? ISLAND_SURFACE_DEBOUNCE_MS;
    this.revealCooldownMs = options.revealCooldownMs ?? ISLAND_SURFACE_REVEAL_COOLDOWN_MS;
    this.holdCooldownMs = options.holdCooldownMs ?? ISLAND_SURFACE_HOLD_COOLDOWN_MS;
    this.wingsCooldownMs = options.wingsCooldownMs ?? ISLAND_SURFACE_WINGS_COOLDOWN_MS;
    this.statusChangeCooldownMs = options.statusChangeCooldownMs ?? ISLAND_SURFACE_STATUS_CHANGE_COOLDOWN_MS;
    this.tintCooldownMs = options.tintCooldownMs ?? ISLAND_SURFACE_TINT_COOLDOWN_MS;
    this.visualGapMs = options.visualGapMs ?? ISLAND_SURFACE_VISUAL_GAP_MS;
    this.maxHoldContinuousMs = options.maxHoldContinuousMs ?? ISLAND_SURFACE_MAX_HOLD_CONTINUOUS_MS;
    this.rateWindowMs = options.rateWindowMs ?? ISLAND_SURFACE_RATE_WINDOW_MS;
    this.rateMax = options.rateMax ?? ISLAND_SURFACE_RATE_MAX;
    this.attentionWindowMs = options.attentionWindowMs ?? ISLAND_SURFACE_ATTENTION_WINDOW_MS;
    this.attentionMax = options.attentionMax ?? ISLAND_SURFACE_ATTENTION_MAX;
    this.dismissDemoteThreshold = options.dismissDemoteThreshold ?? ISLAND_SURFACE_DISMISS_DEMOTE_THRESHOLD;
    this.declaredOverride = options.declaredOf ?? null;
    this.ownedPagesOverride = options.ownedPagesOf ?? null;
    this.ctx = null;
    this.handle = null;
    this.entries = new Map();
    this.attention = new Map();
    this.watchedFibers = new WeakSet();
    this.policy = { allowReveal: true, defaultReveal: Boolean(options.defaultReveal ?? true), allowTint: true, dnd: false, plugins: {}, idleTuckMs: options.idleTuckMs ?? ISLAND_SURFACE_DEFAULT_IDLE_TUCK_MS, ownedPages: null };
  }

  install(ctx) {
    this.ctx = ctx;
    const handlers = {};
    for (const name of Object.keys(ISLAND_SURFACE_DEF.methods)) handlers[name] = (p, c) => this[name](p, c);
    handlers.snapshot = (_p, c) => this.snapshot(c);
    this.handle = this.services.provideBuiltin(ctx, ISLAND_SURFACE_DEF, handlers);

    const offLifecycle = bindSurfaceLifecycle(ctx, this);
    return () => {
      offLifecycle();
      void this.handle?.dispose();
    };
  }

  loaderEntryOf(plugin) {
    return findLoaderEntry(this.ctx, plugin);
  }

  declaredOf(plugin) {
    return resolveDeclaredMetadata(this.ctx, plugin, this.declaredOverride);
  }

  ownedPagesOf(plugin) {
    if (typeof this.ownedPagesOverride === "function") return this.ownedPagesOverride(plugin);
    if (this.policy.ownedPages && typeof this.policy.ownedPages === "object" && Object.hasOwn(this.policy.ownedPages, plugin)) {
      return this.policy.ownedPages[plugin];
    }
    return null;
  }

  attentionOf(plugin) {
    let state = this.attention.get(plugin);
    if (!state) this.attention.set(plugin, (state = createAttentionState()));
    return state;
  }

  demotionOf(plugin) {
    return this.attention.get(plugin)?.demoted ?? null;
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
    for (const entry of entries) if (entry.innerFiber?.state === 2) active.add(entry.options?.id);
    for (const plugin of [...this.entries.keys()]) {
      if (this.loaderEntryOf(plugin) && !active.has(plugin)) this.release(plugin);
    }
  }

  entryOf(plugin) {
    this.watchPlugin(plugin);
    let entry = this.entries.get(plugin);
    if (!entry) this.entries.set(plugin, (entry = createSurfaceEntry(plugin)));
    return entry;
  }

  checkRateLimit(entry, method) {
    return checkEntryRateLimit(entry, method, this.now(), this.rateWindowMs, this.rateMax);
  }

  scheduleExpiry(entry, kind, ttlMs) {
    clearEntryTimer(entry, kind);
    if (ttlMs === null || ttlMs === undefined) return;
    const timer = setTimeout(() => {
      entry.timers[kind] = null;
      if (entry[kind] === null) return;
      if (kind === "hold") recordHoldEnded(entry, this.attentionOf(entry.plugin), this.now());
      entry[kind] = null;
      this.emitNow(entry);
    }, ttlMs);
    timer.unref?.();
    entry.timers[kind] = timer;
  }

  emitNow(entry = null) {
    if (entry?.emitTimer !== null && entry?.emitTimer !== undefined) {
      clearTimeout(entry.emitTimer);
      entry.emitTimer = null;
    }
    if (entry) entry.lastEmitAt = this.now();
    this.handle?.emit("changed", this.buildSnapshot());
  }

  scheduleEmit(entry, immediate = false) {
    if (immediate || this.debounceMs <= 0) return this.emitNow(entry);
    const wait = entry.lastEmitAt + this.debounceMs - this.now();
    if (wait <= 0 && entry.emitTimer === null) return this.emitNow(entry);
    if (entry.emitTimer !== null) return;
    const timer = setTimeout(() => {
      entry.emitTimer = null;
      this.emitNow(entry);
    }, Math.max(1, wait));
    timer.unref?.();
    entry.emitTimer = timer;
  }

  buildSnapshot(scopedPlugin = null) {
    return buildSurfaceSnapshot(this.entries, this.attention, this.policy.dnd, this.now(), scopedPlugin);
  }

  elevatedAllowed(plugin) {
    return this.policy.plugins?.[plugin]?.elevated === true && !this.demotionOf(plugin);
  }

  holdAllowed(plugin) {
    const override = this.policy.plugins?.[plugin];
    return override && typeof override.hold === "boolean" ? override.hold : true;
  }

  tintAllowed(plugin) {
    if (this.policy.allowTint === false) return false;
    const override = this.policy.plugins?.[plugin];
    if (override?.surface === false) return false;
    return override?.glow !== false;
  }

  revealAllowed(plugin, force = false) {
    if (!this.policy.allowReveal) return false;
    const override = this.policy.plugins?.[plugin];
    if (force) return override?.forceReveal === true;
    return override && typeof override.reveal === "boolean" ? override.reveal : this.policy.defaultReveal;
  }

  surfaceAllowed(plugin) {
    const override = this.policy.plugins?.[plugin];
    return override && typeof override.surface === "boolean" ? override.surface : true;
  }

  urgentPageAllowed(plugin) {
    return this.surfaceAllowed(plugin) && this.policy.plugins?.[plugin]?.urgentPage === true && !this.demotionOf(plugin);
  }

  statusAllowed(plugin) {
    return this.surfaceAllowed(plugin) && this.policy.plugins?.[plugin]?.status === true && !this.demotionOf(plugin);
  }

  consumeAttention(plugin, at) {
    if (this.policy.dnd) return { allowed: false, reason: "dnd" };
    const res = consumeAttentionQuota(this.attentionOf(plugin), at, { windowMs: this.attentionWindowMs, max: this.attentionMax });
    this.attention.set(plugin, res.state);
    return res;
  }

  setLine(params, caller) {
    const plugin = surfacePluginCaller("setLine", caller);
    const entry = this.entryOf(plugin);
    const at = this.checkRateLimit(entry, "setLine");
    const parsed = parseLineInput(params, {
      declared: this.declaredOf(plugin),
      elevatedAllowed: this.elevatedAllowed(plugin),
      demoted: Boolean(this.demotionOf(plugin)),
      at,
    });
    entry.line = parsed.state;
    this.scheduleExpiry(entry, "line", parsed.ttlMs);
    this.scheduleEmit(entry);
    return { accepted: true, lane: parsed.state.lane, priority: parsed.state.priority, text: parsed.state.text, expiresAt: parsed.state.expiresAt, ...(parsed.demoted ? { demoted: true } : {}) };
  }

  setGlow(params, caller) {
    const plugin = surfacePluginCaller("setGlow", caller);
    const entry = this.entryOf(plugin);
    const at = this.checkRateLimit(entry, "setGlow");
    const parsed = parseGlowInput(params, { declared: this.declaredOf(plugin), elevatedAllowed: this.elevatedAllowed(plugin), demoted: Boolean(this.demotionOf(plugin)), at });
    if (parsed.demoted) {
      clearEntryTimer(entry, "glow");
      if (entry.glow !== null) {
        entry.glow = null;
        this.scheduleEmit(entry);
      }
      return { accepted: false, reason: "demoted" };
    }
    if (this.policy.dnd) return { accepted: false, reason: "dnd" };
    entry.glow = parsed.state;
    this.scheduleExpiry(entry, "glow", parsed.ttlMs);
    this.scheduleEmit(entry);
    return { accepted: true, lane: parsed.state.lane, priority: parsed.state.priority, tone: parsed.state.tone, pulse: parsed.state.pulse, expiresAt: parsed.state.expiresAt };
  }

  setProgress(params, caller) {
    const plugin = surfacePluginCaller("setProgress", caller);
    const entry = this.entryOf(plugin);
    const at = this.checkRateLimit(entry, "setProgress");
    const parsed = parseProgressInput(params, at);
    entry.progress = parsed.state;
    this.scheduleExpiry(entry, "progress", parsed.ttlMs);
    this.scheduleEmit(entry);
    return { accepted: true, expiresAt: parsed.state.expiresAt };
  }

  setHoverCard(params, caller) {
    const plugin = surfacePluginCaller("setHoverCard", caller);
    const entry = this.entryOf(plugin);
    const at = this.checkRateLimit(entry, "setHoverCard");
    const parsed = parseHoverCardInput(params, {
      plugin,
      declared: this.declaredOf(plugin),
      elevatedAllowed: this.elevatedAllowed(plugin),
      demoted: Boolean(this.demotionOf(plugin)),
      at,
    });
    entry.hoverCard = parsed.state;
    this.scheduleExpiry(entry, "hoverCard", parsed.ttlMs);
    this.scheduleEmit(entry);
    return { accepted: true, expiresAt: parsed.state.expiresAt, urgent: parsed.state.urgent, ...(parsed.urgentReason ? { reason: parsed.urgentReason } : {}) };
  }

  clear(params, caller) {
    const plugin = surfacePluginCaller("clear", caller);
    const kinds = parseClearKinds(params);
    const entry = this.entries.get(plugin);
    if (!entry) return { cleared: true };
    let changed = false;
    for (const kind of kinds) {
      const gated = kind === "status" ? gateStatusClear(this, entry) : gateVisualClear(this, entry, kind);
      if (gated === "deferred") continue;
      if (gated === "applied") {
        changed = true;
        continue;
      }
      if (entry[kind] !== null) {
        if (kind === "hold") recordHoldEnded(entry, this.attentionOf(plugin), this.now());
        entry[kind] = null;
        changed = true;
      }
      clearEntryTimer(entry, kind);
    }
    if (changed) this.scheduleEmit(entry, true);
    return { cleared: true };
  }

  snapshot(caller) {
    checkSurfaceRestricted("snapshot", caller);
    const scoped = resolveSnapshotScope(caller, (id) => Boolean(this.loaderEntryOf(id)));
    return this.buildSnapshot(scoped);
  }

  setPolicy(params, caller) {
    checkSurfaceWindowOnly("setPolicy", caller);
    const prevDnd = this.policy.dnd;
    const prevAllowTint = this.policy.allowTint;
    this.policy = normalizePolicyInput(params, this.policy, this.now());
    const demotionsChanged = syncPolicyDemotions(params.demotions, this.attention, (id) => this.attentionOf(id), this.entries);
    const pagesChanged = reconcilePendingPageClaims(this.entries, this.policy.ownedPages, ["badge", "pageRequest"]);
    if (flushAllVisual(this) || demotionsChanged || pagesChanged || this.policy.dnd !== prevDnd || this.policy.allowTint !== prevAllowTint) this.emitNow();
    return { ok: true };
  }

  flushVisual(plugin = null) {
    const entry = plugin ? this.entries.get(plugin) : null;
    const applied = plugin ? Boolean(entry) && flushEntryVisual(this, entry) : flushAllVisual(this);
    if (applied) this.emitNow(entry);
    return applied;
  }

  release(plugin) {
    if (this.policy.ownedPages && Object.hasOwn(this.policy.ownedPages, plugin)) {
      delete this.policy.ownedPages[plugin];
    }
    const entry = this.entries.get(plugin);
    if (!entry) return;
    if (entry.hold) recordHoldEnded(entry, this.attentionOf(plugin), this.now());
    clearAllEntryTimers(entry);
    const hadContent = hasAnyContent(entry);
    this.entries.delete(plugin);
    if (hadContent) this.handle?.emit("changed", this.buildSnapshot());
  }

  releaseAll() {
    for (const entry of this.entries.values()) clearAllEntryTimers(entry);
    this.entries.clear();
  }
}

const SURFACE_DELEGATES = {
  setHold: setSurfaceHold,
  requestReveal: requestSurfaceReveal,
  reportFeedback: reportSurfaceFeedback,
  restorePlugin: restoreSurfacePlugin,
  showBanner: showSurfaceBanner,
  flashWings: flashSurfaceWings,
  requestPage: requestSurfacePage,
  setStatus: setSurfaceStatus,
  setTrail: setSurfaceTrail,
  setSideRow: setSurfaceSideRow,
  setBadge: setSurfaceBadge,
  setTint: setSurfaceTint,
};

for (const [name, run] of Object.entries(SURFACE_DELEGATES)) {
  IslandSurface.prototype[name] = function delegate(params, caller) {
    return run(this, params, caller);
  };
}
