import type {
  IslandSurfaceGlowLane,
  IslandSurfaceGlowTone,
  IslandSurfaceLineSegment,
  IslandSurfacePluginLane,
  IslandSurfacePluginState,
  IslandSurfaceSnapshot,
} from "@fuyu/plugin-services";
import {
  DEFAULT_PLUGIN_SURFACE_PREFS_STATE,
  resolvedPluginSurfacePref,
  type PluginSurfacePrefsState,
} from "../../lib/plugin-surface-prefs/prefs.ts";
import {
  GLOW_PRIORITY,
  LINE_PRIORITY,
  type IslandContribution,
  type IslandGlowContribution,
  type IslandHoverCardContribution,
  type IslandLineContribution,
  type IslandPlaybackContribution,
} from "./islandContributions.ts";
import { isSafeSurfaceCoverUrl } from "./islandSurfaceCover.ts";
import { revealKeyOf, type ActivePluginReveal } from "./islandSurfaceDismiss.ts";
import {
  SURFACE_BANNER_ACTION_PREFIX,
  SURFACE_BANNER_GROW_SIZE,
  SURFACE_BANNER_ITEM,
  SURFACE_WINGS_ITEM,
  mapInterruptContributions,
  type ActivePluginPageRequest,
  type ActivePluginSurfaceBanner,
  type ActivePluginSurfaceStatus,
  type ActivePluginSurfaceWings,
} from "./islandSurfaceInterruptBridge.ts";

export {
  isSafeSurfaceCoverUrl,
  SURFACE_BANNER_ACTION_PREFIX,
  SURFACE_BANNER_GROW_SIZE,
  SURFACE_BANNER_ITEM,
  SURFACE_WINGS_ITEM,
  type ActivePluginPageRequest,
  type ActivePluginSurfaceBanner,
  type ActivePluginSurfaceStatus,
  type ActivePluginSurfaceWings,
};

export const SURFACE_LINE_ITEM = "plugin-kernel.surface-line";
export const SURFACE_LINE_ACTION = "plugin-kernel.surface-line.action";
export const SURFACE_CARD_ACTION_PREFIX = "plugin-surface:action:";
export const SURFACE_CARD_SECONDARY_PREFIX = "plugin-surface:secondary:";

const MAX_ACTIVE_LINE_PRIORITY = LINE_PRIORITY.agentInterjection - 2;
const MAX_ELEVATED_LINE_PRIORITY = 79;
const MIN_ELEVATED_LINE_PRIORITY = 50;
const MIN_ACTIVE_LINE_PRIORITY = 30;
const MAX_BACKGROUND_LINE_PRIORITY = 29;
const MAX_ACTIVE_GLOW_PRIORITY = GLOW_PRIORITY.agentDone - 8;
const MIN_ACTIVE_GLOW_PRIORITY = 35;
const MIN_ELEVATED_GLOW_PRIORITY = 50;
const MAX_ELEVATED_GLOW_PRIORITY = GLOW_PRIORITY.microphone - 1;
const FIXED_PROGRESS_WINDOW_MS = 10_000_000;
const CARD_BASE_PRIORITY = 20;
const CARD_URGENT_PRIORITY = 38;

const LANE_RANK: Readonly<Record<IslandSurfacePluginLane, number>> = Object.freeze({
  background: 0,
  active: 1,
  elevated: 2,
});

export const SURFACE_GLOW_COLORS: Readonly<Record<IslandSurfaceGlowTone, string>> = Object.freeze({
  accent: "var(--color-accent, #5ac8fa)",
  success: "var(--mint-text, #30d158)",
  warning: "var(--warning-text, #ff9f0a)",
  danger: "var(--error-text, #ff453a)",
  info: "var(--info-text, #64d2ff)",
});

export interface ActivePluginSurfaceLine {
  plugin: string;
  text: string;
  icon?: string;
  segments?: readonly IslandSurfaceLineSegment[];
  command?: string;
  lane: IslandSurfacePluginLane;
  priority: number;
  drop?: boolean;
  always?: boolean;
}

export interface SurfaceActionBinding {
  plugin: string;
  command: string;
}

export interface MappedIslandSurface {
  contributions: IslandContribution[];
  activeLine: ActivePluginSurfaceLine | null;
  actions: Readonly<Record<string, SurfaceActionBinding>>;
  activeReveal: ActivePluginReveal | null;
  activeRevealPlugins: readonly string[];
  activeBanner: ActivePluginSurfaceBanner | null;
  activeWings: ActivePluginSurfaceWings | null;
  activePageRequest: ActivePluginPageRequest | null;
  activeStatus: ActivePluginSurfaceStatus | null;
  nextExpiryAt: number | null;
}

function isLive(expiresAt: number | null | undefined, now: number): boolean {
  return expiresAt === null || expiresAt === undefined || expiresAt > now;
}

function earliest(current: number | null, candidate: number | null | undefined, now: number): number | null {
  if (candidate === null || candidate === undefined || candidate <= now) return current;
  return current === null ? candidate : Math.min(current, candidate);
}

function resolveLineLane(entry: NonNullable<IslandSurfacePluginState["line"]>, elevatedAllowed: boolean, demoted: boolean): IslandSurfacePluginLane {
  if (demoted) return "background";
  const requested = entry.lane ?? (entry.level === "ambient" ? "background" : entry.level === "elevated" ? "elevated" : "active");
  if (requested === "elevated") return elevatedAllowed ? "elevated" : "active";
  return requested === "background" ? "background" : "active";
}

function clampLinePriority(lane: IslandSurfacePluginLane, raw: number): number {
  const value = Number.isFinite(raw) ? Math.round(raw) : 25;
  if (lane === "background") return Math.min(MAX_BACKGROUND_LINE_PRIORITY, Math.max(1, value));
  if (lane === "elevated") return Math.min(MAX_ELEVATED_LINE_PRIORITY, Math.max(MIN_ELEVATED_LINE_PRIORITY, value));
  return Math.min(MAX_ACTIVE_LINE_PRIORITY, Math.max(MIN_ACTIVE_LINE_PRIORITY, value));
}

function resolveGlowLane(entry: NonNullable<IslandSurfacePluginState["glow"]>, elevatedAllowed: boolean): IslandSurfaceGlowLane {
  return entry.lane === "elevated" && elevatedAllowed ? "elevated" : "active";
}

function clampGlowPriority(lane: IslandSurfaceGlowLane, raw: number): number {
  const value = Number.isFinite(raw) ? Math.round(raw) : MIN_ACTIVE_GLOW_PRIORITY;
  if (lane === "elevated") return Math.min(MAX_ELEVATED_GLOW_PRIORITY, Math.max(MIN_ELEVATED_GLOW_PRIORITY, value));
  return Math.min(MAX_ACTIVE_GLOW_PRIORITY, Math.max(MIN_ACTIVE_GLOW_PRIORITY, value));
}

function beatsCandidate(
  next: { lane: IslandSurfacePluginLane; priority: number; updatedAt: number },
  current: { lane: IslandSurfacePluginLane; priority: number; updatedAt: number } | null,
): boolean {
  if (!current) return true;
  const laneDelta = LANE_RANK[next.lane] - LANE_RANK[current.lane];
  if (laneDelta !== 0) return laneDelta > 0;
  if (next.updatedAt !== current.updatedAt) return next.updatedAt > current.updatedAt;
  return next.priority > current.priority;
}

function progressContribution(entry: IslandSurfacePluginState, now: number): IslandPlaybackContribution | null {
  const progress = entry.progress;
  if (!progress || !isLive(progress.expiresAt, now)) return null;
  if (typeof progress.startedAt === "number" && typeof progress.durationMs === "number" && progress.durationMs > 0) {
    return { kind: "playback", startedAt: progress.startedAt, durationMs: progress.durationMs };
  }
  if (typeof progress.value === "number" && Number.isFinite(progress.value)) {
    const ratio = Math.min(1, Math.max(0, progress.value));
    return {
      kind: "playback",
      startedAt: now - Math.round(ratio * FIXED_PROGRESS_WINDOW_MS),
      durationMs: FIXED_PROGRESS_WINDOW_MS,
    };
  }
  return null;
}

export function mapSurfaceSnapshot(
  snapshot: IslandSurfaceSnapshot | null,
  prefs: PluginSurfacePrefsState = DEFAULT_PLUGIN_SURFACE_PREFS_STATE,
  options: {
    now?: number;
    pagesByPlugin?: ReadonlyMap<string, string>;
    ownedPagesByPlugin?: ReadonlyMap<string, ReadonlySet<string>>;
    defaultPage?: string;
    dnd?: boolean;
    dismissedReveals?: ReadonlySet<string>;
    dismissedPageRequests?: ReadonlySet<string>;
  } = {},
): MappedIslandSurface {
  const now = options.now ?? Date.now();
  const defaultPage = options.defaultPage ?? "todo";
  const dnd = options.dnd === true || snapshot?.dnd === true;
  if (!snapshot || !Array.isArray(snapshot.plugins) || snapshot.plugins.length === 0) {
    return {
      contributions: [],
      activeLine: null,
      actions: {},
      activeReveal: null,
      activeRevealPlugins: [],
      activeBanner: null,
      activeWings: null,
      activePageRequest: null,
      activeStatus: null,
      nextExpiryAt: null,
    };
  }

  let bestLine: (ActivePluginSurfaceLine & { updatedAt: number }) | null = null;
  let bestGlow: (IslandGlowContribution & { lane: IslandSurfaceGlowLane; updatedAt: number }) | null = null;
  let bestProgress: { playback: IslandPlaybackContribution; updatedAt: number } | null = null;
  const hoverCards: IslandHoverCardContribution[] = [];
  const actions: Record<string, SurfaceActionBinding> = {};
  let activeReveal: ActivePluginReveal | null = null;
  let holdReason: string | null = null;
  let nextExpiryAt: number | null = null;

  for (const entry of snapshot.plugins) {
    if (!entry || typeof entry.plugin !== "string" || !entry.plugin) continue;
    const pref = resolvedPluginSurfacePref(prefs, entry.plugin);
    const demoted = Boolean(entry.demotion || prefs.demotions?.[entry.plugin] || snapshot.demotions?.[entry.plugin]);

    if (pref.surface && entry.line && isLive(entry.line.expiresAt, now)) {
      nextExpiryAt = earliest(nextExpiryAt, entry.line.expiresAt, now);
      const lane = resolveLineLane(entry.line, pref.elevated && !dnd, demoted || dnd);
      const priority = clampLinePriority(lane, entry.line.priority);
      const drop = !dnd && lane === "elevated" && entry.line.drop === true;
      const always = !dnd && lane === "elevated" && entry.line.always === true;
      const candidate: ActivePluginSurfaceLine & { updatedAt: number } = {
        plugin: entry.plugin,
        text: entry.line.text,
        ...(entry.line.icon ? { icon: entry.line.icon } : {}),
        ...(entry.line.segments?.length ? { segments: entry.line.segments } : {}),
        ...(entry.line.command ? { command: entry.line.command } : {}),
        lane,
        priority,
        ...(drop ? { drop: true } : {}),
        ...(always ? { always: true } : {}),
        updatedAt: entry.line.updatedAt,
      };
      if (beatsCandidate(candidate, bestLine)) bestLine = candidate;
    }

    if (!dnd && !demoted && pref.glow && entry.glow && isLive(entry.glow.expiresAt, now)) {
      nextExpiryAt = earliest(nextExpiryAt, entry.glow.expiresAt, now);
      const color = SURFACE_GLOW_COLORS[entry.glow.tone];
      if (color) {
        const lane = resolveGlowLane(entry.glow, pref.elevated);
        const priority = clampGlowPriority(lane, entry.glow.priority);
        const candidate: IslandGlowContribution & { lane: IslandSurfaceGlowLane; updatedAt: number } = {
          kind: "glow",
          color,
          priority,
          reason: `plugin-surface.${entry.plugin}`,
          ...(entry.glow.pulse ? { pulse: true } : {}),
          lane,
          updatedAt: entry.glow.updatedAt,
        };
        if (beatsCandidate(candidate, bestGlow)) bestGlow = candidate;
      }
    }

    if (pref.surface && entry.progress && isLive(entry.progress.expiresAt, now)) {
      nextExpiryAt = earliest(nextExpiryAt, entry.progress.expiresAt, now);
      const playback = progressContribution(entry, now);
      if (playback && (!bestProgress || entry.progress.updatedAt > bestProgress.updatedAt)) {
        bestProgress = { playback, updatedAt: entry.progress.updatedAt };
      }
    }

    if (pref.surface && entry.hoverCard && isLive(entry.hoverCard.expiresAt, now)) {
      nextExpiryAt = earliest(nextExpiryAt, entry.hoverCard.expiresAt, now);
      const card = entry.hoverCard;
      const actionId = card.action ? `${SURFACE_CARD_ACTION_PREFIX}${entry.plugin}` : undefined;
      const secondaryActionId = card.secondaryAction ? `${SURFACE_CARD_SECONDARY_PREFIX}${entry.plugin}` : undefined;
      if (actionId && card.action) actions[actionId] = { plugin: entry.plugin, command: card.action.command };
      if (secondaryActionId && card.secondaryAction) {
        actions[secondaryActionId] = { plugin: entry.plugin, command: card.secondaryAction.command };
      }
      const cover = isSafeSurfaceCoverUrl(card.cover, entry.plugin);
      const urgent = !dnd && !demoted && pref.elevated && card.urgent === true;
      hoverCards.push({
        kind: "hoverCard",
        id: `plugin-surface:${entry.plugin}`,
        category: "plugin",
        priority: urgent ? CARD_URGENT_PRIORITY : CARD_BASE_PRIORITY,
        ...(urgent ? { urgent: true } : {}),
        page: options.pagesByPlugin?.get(entry.plugin) ?? defaultPage,
        title: card.title,
        subtitle: card.subtitle,
        ...(card.badge ? { badge: card.badge } : {}),
        ...(cover ? { cover } : {}),
        ...(card.chips ? { chips: card.chips } : {}),
        ...(actionId && card.action ? { actionId, actionLabel: card.action.label, ...(card.action.icon ? { actionIcon: card.action.icon } : {}) } : {}),
        ...(secondaryActionId && card.secondaryAction
          ? {
              secondaryActionId,
              secondaryActionLabel: card.secondaryAction.label,
              ...(card.secondaryAction.icon ? { secondaryActionIcon: card.secondaryAction.icon } : {}),
            }
          : {}),
      });
    }

    if (!dnd && !demoted && pref.hold && entry.hold && isLive(entry.hold.expiresAt, now)) {
      nextExpiryAt = earliest(nextExpiryAt, entry.hold.expiresAt, now);
      holdReason ??= `plugin-surface.hold.${entry.plugin}`;
    }

    if (
      !dnd &&
      !demoted &&
      entry.reveal &&
      isLive(entry.reveal.expiresAt, now) &&
      !options.dismissedReveals?.has(revealKeyOf({ plugin: entry.plugin, requestedAt: entry.reveal.requestedAt }))
    ) {
      const wantsForce = entry.reveal.force === true;
      const allowed = wantsForce ? pref.forceReveal : pref.reveal;
      if (allowed) {
        nextExpiryAt = earliest(nextExpiryAt, entry.reveal.expiresAt, now);
        const mode: "always" | "allowed" = wantsForce ? "always" : "allowed";
        const candidate: ActivePluginReveal = {
          plugin: entry.plugin,
          mode,
          requestedAt: entry.reveal.requestedAt,
          expiresAt: entry.reveal.expiresAt,
        };
        if (
          !activeReveal ||
          (candidate.mode === "always" && activeReveal.mode !== "always") ||
          (candidate.mode === activeReveal.mode && candidate.requestedAt > activeReveal.requestedAt)
        ) {
          activeReveal = candidate;
        }
        if (entry.reveal.holdUntil > now) {
          nextExpiryAt = earliest(nextExpiryAt, entry.reveal.holdUntil, now);
          holdReason ??= `plugin-surface.${entry.plugin}`;
        }
      }
    }
  }

  const contributions: IslandContribution[] = [];
  let activeLine: ActivePluginSurfaceLine | null = null;
  if (bestLine) {
    activeLine = {
      plugin: bestLine.plugin,
      text: bestLine.text,
      ...(bestLine.icon ? { icon: bestLine.icon } : {}),
      ...(bestLine.segments ? { segments: bestLine.segments } : {}),
      ...(bestLine.command ? { command: bestLine.command } : {}),
      lane: bestLine.lane,
      priority: bestLine.priority,
      ...(bestLine.drop ? { drop: true } : {}),
      ...(bestLine.always ? { always: true } : {}),
    };
    const lineContribution: IslandLineContribution = {
      kind: "line",
      item: SURFACE_LINE_ITEM,
      priority: bestLine.priority,
      measure: bestLine.text,
      label: bestLine.text,
      page: options.pagesByPlugin?.get(bestLine.plugin),
      ...(bestLine.command ? { action: SURFACE_LINE_ACTION } : {}),
      ...(bestLine.drop ? { drop: true } : {}),
      ...(bestLine.always ? { always: true } : {}),
    };
    if (bestLine.command) actions[SURFACE_LINE_ACTION] = { plugin: bestLine.plugin, command: bestLine.command };
    contributions.push(lineContribution);
  }
  if (bestGlow) {
    const { updatedAt: _updatedAt, lane: _lane, ...glow } = bestGlow;
    contributions.push(glow);
  }
  if (bestProgress) contributions.push(bestProgress.playback);
  contributions.push(...hoverCards);
  if (activeReveal) contributions.push({ kind: "reveal", reveal: activeReveal.mode, plugin: activeReveal.plugin });
  if (holdReason) contributions.push({ kind: "hold", reason: holdReason, recall: false });

  const interrupts = mapInterruptContributions(snapshot, prefs, {
    now,
    dnd,
    ownedPagesByPlugin: options.ownedPagesByPlugin,
    dismissedPageRequests: options.dismissedPageRequests,
  });
  contributions.push(...interrupts.contributions);
  Object.assign(actions, interrupts.actions);
  nextExpiryAt = earliest(nextExpiryAt, interrupts.nextExpiryAt, now);

  return {
    contributions,
    activeLine,
    actions,
    activeReveal,
    activeRevealPlugins: activeReveal ? [activeReveal.plugin] : [],
    activeBanner: interrupts.activeBanner,
    activeWings: interrupts.activeWings,
    activePageRequest: interrupts.activePageRequest,
    activeStatus: interrupts.activeStatus,
    nextExpiryAt,
  };
}
