import {
  ATTENTION_DISMISS_DEMOTE_THRESHOLD,
  ATTENTION_MAX_PER_WINDOW,
  ATTENTION_WINDOW_MS,
  consumeAttentionQuota,
  createAttentionState,
  recordAttentionDismiss,
  refundAttentionQuota,
  restoreAttentionState,
} from "./islandSurfaceArbitration.mjs";
import {
  ISLAND_SURFACE_DEF,
  applyHoldRequest,
  bindSurfaceLifecycle,
  buildSurfaceSnapshot,
  checkEntryRateLimit,
  checkSurfaceRestricted,
  checkSurfaceWindowOnly,
  clearAllEntryTimers,
  clearEntryTimer,
  createSurfaceEntry,
  enforceDemotionOnEntry,
  findLoaderEntry,
  hasAnyContent,
  normalizePolicyInput,
  recordHoldEnded,
  resolveDeclaredMetadata,
  resolveSnapshotScope,
  syncPolicyDemotions,
} from "./islandSurfaceCommon.mjs";
import {
  MAX_HOLD_CONTINUOUS_MS,
  parseClearKinds,
  parseFeedbackInput,
  parseGlowInput,
  parseHoldInput,
  parseHoverCardInput,
  parseLineInput,
  parseProgressInput,
  parseRestoreInput,
  parseRevealInput,
  surfacePluginCaller,
} from "./islandSurfaceValidate.mjs";

const MIN_REVEAL_MS = 1_500;
export const ISLAND_SURFACE_DEBOUNCE_MS = 250;
export const ISLAND_SURFACE_REVEAL_COOLDOWN_MS = 30_000;
export const ISLAND_SURFACE_HOLD_COOLDOWN_MS = 30_000;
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
    this.maxHoldContinuousMs = options.maxHoldContinuousMs ?? ISLAND_SURFACE_MAX_HOLD_CONTINUOUS_MS;
    this.rateWindowMs = options.rateWindowMs ?? ISLAND_SURFACE_RATE_WINDOW_MS;
    this.rateMax = options.rateMax ?? ISLAND_SURFACE_RATE_MAX;
    this.attentionWindowMs = options.attentionWindowMs ?? ISLAND_SURFACE_ATTENTION_WINDOW_MS;
    this.attentionMax = options.attentionMax ?? ISLAND_SURFACE_ATTENTION_MAX;
    this.dismissDemoteThreshold = options.dismissDemoteThreshold ?? ISLAND_SURFACE_DISMISS_DEMOTE_THRESHOLD;
    this.declaredOverride = options.declaredOf ?? null;
    this.ctx = null;
    this.handle = null;
    this.entries = new Map();
    this.attention = new Map();
    this.watchedFibers = new WeakSet();
    this.policy = { allowReveal: true, defaultReveal: Boolean(options.defaultReveal ?? true), dnd: false, plugins: {} };
  }

  install(ctx) {
    this.ctx = ctx;
    this.handle = this.services.provideBuiltin(ctx, ISLAND_SURFACE_DEF, {
      setLine: (p, c) => this.setLine(p, c),
      setGlow: (p, c) => this.setGlow(p, c),
      setProgress: (p, c) => this.setProgress(p, c),
      setHoverCard: (p, c) => this.setHoverCard(p, c),
      setHold: (p, c) => this.setHold(p, c),
      requestReveal: (p, c) => this.requestReveal(p, c),
      clear: (p, c) => this.clear(p, c),
      snapshot: (_p, c) => this.snapshot(c),
      setPolicy: (p, c) => this.setPolicy(p, c),
      reportFeedback: (p, c) => this.reportFeedback(p, c),
      restorePlugin: (p, c) => this.restorePlugin(p, c),
    });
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

  revealAllowed(plugin, force = false) {
    if (!this.policy.allowReveal) return false;
    const override = this.policy.plugins?.[plugin];
    if (force) return override?.forceReveal === true;
    return override && typeof override.reveal === "boolean" ? override.reveal : this.policy.defaultReveal;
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
      dnd: this.policy.dnd,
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
    return { accepted: true, expiresAt: parsed.state.expiresAt };
  }

  setHold(params, caller) {
    const plugin = surfacePluginCaller("setHold", caller);
    const entry = this.entryOf(plugin);
    const at = this.checkRateLimit(entry, "setHold");
    const parsed = parseHoldInput(params, at);
    if (this.policy.dnd) return { accepted: false, reason: "dnd" };
    if (this.demotionOf(plugin)) return { accepted: false, reason: "demoted" };
    if (!this.holdAllowed(plugin)) return { accepted: false, reason: "disabled" };
    const result = applyHoldRequest(entry, this.attentionOf(plugin), at, parsed, {
      holdCooldownMs: this.holdCooldownMs,
      maxHoldContinuousMs: this.maxHoldContinuousMs,
      consumeQuota: () => this.consumeAttention(plugin, at),
    });
    if (!result.accepted) return result;
    entry.hold = result.state;
    this.scheduleExpiry(entry, "hold", result.ttlMs);
    this.scheduleEmit(entry);
    return {
      accepted: true,
      expiresAt: result.expiresAt,
      capExpiresAt: result.capExpiresAt,
      ...(result.remainingQuota !== undefined ? { remainingQuota: result.remainingQuota } : {}),
    };
  }

  requestReveal(params, caller) {
    const plugin = surfacePluginCaller("requestReveal", caller);
    const entry = this.entryOf(plugin);
    const at = this.checkRateLimit(entry, "requestReveal");
    const { reason, holdMs, force } = parseRevealInput(params, { declared: this.declaredOf(plugin) });
    if (this.policy.dnd) return { accepted: false, reason: "dnd" };
    if (this.demotionOf(plugin)) return { accepted: false, reason: "demoted" };
    if (!this.revealAllowed(plugin, force)) return { accepted: false, reason: "disabled" };
    const att = this.attentionOf(plugin);
    const elapsed = at - (att.lastRevealAt ?? -Infinity);
    if (elapsed < this.revealCooldownMs) return { accepted: false, reason: "rate-limited", retryAfterMs: this.revealCooldownMs - elapsed };
    const quota = this.consumeAttention(plugin, at);
    if (!quota.allowed) return { accepted: false, reason: quota.reason, ...(quota.retryAfterMs ? { retryAfterMs: quota.retryAfterMs } : {}) };
    const duration = Math.max(holdMs, MIN_REVEAL_MS);
    const expiresAt = at + duration;
    this.attentionOf(plugin).lastRevealAt = at;
    entry.reveal = { ...(reason ? { reason } : {}), ...(force ? { force: true } : {}), holdMs, holdUntil: holdMs > 0 ? at + holdMs : 0, requestedAt: at, expiresAt };
    this.scheduleExpiry(entry, "reveal", duration);
    this.scheduleEmit(entry);
    return { accepted: true, holdMs, expiresAt, remainingQuota: quota.remaining };
  }

  clear(params, caller) {
    const plugin = surfacePluginCaller("clear", caller);
    const kinds = parseClearKinds(params);
    const entry = this.entries.get(plugin);
    if (!entry) return { cleared: true };
    let changed = false;
    for (const kind of kinds) {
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
    this.policy = normalizePolicyInput(params, this.policy);
    const demotionsChanged = syncPolicyDemotions(params.demotions, this.attention, (id) => this.attentionOf(id), this.entries);
    if (demotionsChanged || this.policy.dnd !== prevDnd) this.emitNow();
    return { ok: true };
  }

  reportFeedback(params, caller) {
    checkSurfaceWindowOnly("reportFeedback", caller);
    const { plugin, kind } = parseFeedbackInput(params);
    const at = this.now();
    const current = this.attentionOf(plugin);
    if (kind === "action") {
      const { state } = refundAttentionQuota(current, at, { windowMs: this.attentionWindowMs });
      this.attention.set(plugin, state);
      return { ok: true, demoted: Boolean(state.demoted), demotion: state.demoted ? { ...state.demoted } : null };
    }
    const { demotedNow, state } = recordAttentionDismiss(current, at, { threshold: this.dismissDemoteThreshold, windowMs: this.attentionWindowMs });
    this.attention.set(plugin, state);
    if (demotedNow) {
      enforceDemotionOnEntry(this.entries.get(plugin));
      this.emitNow(this.entries.get(plugin) ?? null);
    }
    return { ok: true, demoted: Boolean(state.demoted), demotion: state.demoted ? { ...state.demoted } : null };
  }

  restorePlugin(params, caller) {
    checkSurfaceWindowOnly("restorePlugin", caller);
    const { plugin } = parseRestoreInput(params);
    const current = this.attentionOf(plugin);
    const wasDemoted = Boolean(current.demoted);
    this.attention.set(plugin, restoreAttentionState(current, this.now()));
    if (wasDemoted) this.emitNow(this.entries.get(plugin) ?? null);
    return { ok: true, restored: wasDemoted };
  }

  release(plugin) {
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
