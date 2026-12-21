import type {
  IslandSurfaceGlowLane,
  IslandSurfaceLineSegment,
  IslandSurfacePluginLane,
  IslandSurfaceSnapshot,
} from "@fuyu/plugin-services";
import {
  DEFAULT_PLUGIN_SURFACE_PREFS_STATE,
  resolvedPluginSurfacePref,
  type PluginSurfacePrefsState,
} from "../../lib/plugin-surface-prefs/prefs.ts";
import {
  type IslandContribution,
  type IslandGlowContribution,
  type IslandHoverCardContribution,
  type IslandLineContribution,
  type IslandPlaybackContribution,
} from "./islandContributions.ts";
import {
  mapAmbientSurfaceEntries,
  SURFACE_SIDE_ROW_ACTION_PREFIX,
  SURFACE_SIDE_ROW_PREFIX,
  SURFACE_TRAIL_ACTION,
  SURFACE_TRAIL_ITEM,
  type ActivePluginSurfaceSideRow,
  type ActivePluginSurfaceTrail,
} from "./islandSurfaceAmbient.ts";
import {
  beatsSurfaceCandidate,
  buildProgressContribution,
  clampBridgeGlowPriority,
  clampBridgeLinePriority,
  earliestExpiry,
  isSafeSurfaceCoverUrl,
  isSurfaceLive,
  resolveBridgeGlowLane,
  resolveBridgeLineLane,
  SURFACE_GLOW_COLORS,
} from "./islandSurfaceBridgeRules.ts";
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
  SURFACE_GLOW_COLORS,
  SURFACE_SIDE_ROW_ACTION_PREFIX,
  SURFACE_SIDE_ROW_PREFIX,
  SURFACE_TRAIL_ACTION,
  SURFACE_TRAIL_ITEM,
  SURFACE_WINGS_ITEM,
  type ActivePluginPageRequest,
  type ActivePluginSurfaceBanner,
  type ActivePluginSurfaceSideRow,
  type ActivePluginSurfaceStatus,
  type ActivePluginSurfaceTrail,
  type ActivePluginSurfaceWings,
};

export const SURFACE_LINE_ITEM = "plugin-kernel.surface-line";
export const SURFACE_LINE_ACTION = "plugin-kernel.surface-line.action";
export const SURFACE_CARD_ACTION_PREFIX = "plugin-surface:action:";
export const SURFACE_CARD_SECONDARY_PREFIX = "plugin-surface:secondary:";

const CARD_BASE_PRIORITY = 20;
const CARD_URGENT_PRIORITY = 38;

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
  feedbackKind: "action" | "interact";
}

export interface MappedIslandSurface {
  contributions: IslandContribution[];
  activeLine: ActivePluginSurfaceLine | null;
  activeTrail: ActivePluginSurfaceTrail | null;
  sideRows: readonly ActivePluginSurfaceSideRow[];
  actions: Readonly<Record<string, SurfaceActionBinding>>;
  activeReveal: ActivePluginReveal | null;
  activeRevealPlugins: readonly string[];
  activeBanner: ActivePluginSurfaceBanner | null;
  activeWings: ActivePluginSurfaceWings | null;
  activePageRequest: ActivePluginPageRequest | null;
  activeStatus: ActivePluginSurfaceStatus | null;
  nextExpiryAt: number | null;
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
    allowTint?: boolean;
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
      activeTrail: null,
      sideRows: [],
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

    if (pref.surface && entry.line && isSurfaceLive(entry.line.expiresAt, now)) {
      nextExpiryAt = earliestExpiry(nextExpiryAt, entry.line.expiresAt, now);
      const lane = resolveBridgeLineLane(entry.line, pref.elevated && !dnd, demoted || dnd);
      const priority = clampBridgeLinePriority(lane, entry.line.priority);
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
      if (beatsSurfaceCandidate(candidate, bestLine)) bestLine = candidate;
    }

    if (!dnd && !demoted && pref.glow && entry.glow && isSurfaceLive(entry.glow.expiresAt, now)) {
      nextExpiryAt = earliestExpiry(nextExpiryAt, entry.glow.expiresAt, now);
      const color = SURFACE_GLOW_COLORS[entry.glow.tone];
      if (color) {
        const lane = resolveBridgeGlowLane(entry.glow, pref.elevated);
        const priority = clampBridgeGlowPriority(lane, entry.glow.priority);
        const candidate: IslandGlowContribution & { lane: IslandSurfaceGlowLane; updatedAt: number } = {
          kind: "glow",
          color,
          priority,
          reason: `plugin-surface.${entry.plugin}`,
          ...(entry.glow.pulse ? { pulse: true } : {}),
          lane,
          updatedAt: entry.glow.updatedAt,
        };
        if (beatsSurfaceCandidate(candidate, bestGlow)) bestGlow = candidate;
      }
    }

    if (pref.surface && entry.progress && isSurfaceLive(entry.progress.expiresAt, now)) {
      nextExpiryAt = earliestExpiry(nextExpiryAt, entry.progress.expiresAt, now);
      const playback = buildProgressContribution(entry, now);
      if (playback && (!bestProgress || entry.progress.updatedAt > bestProgress.updatedAt)) {
        bestProgress = { playback, updatedAt: entry.progress.updatedAt };
      }
    }

    if (pref.surface && entry.hoverCard && isSurfaceLive(entry.hoverCard.expiresAt, now)) {
      nextExpiryAt = earliestExpiry(nextExpiryAt, entry.hoverCard.expiresAt, now);
      const card = entry.hoverCard;
      const actionId = card.action ? `${SURFACE_CARD_ACTION_PREFIX}${entry.plugin}` : undefined;
      const secondaryActionId = card.secondaryAction ? `${SURFACE_CARD_SECONDARY_PREFIX}${entry.plugin}` : undefined;
      if (actionId && card.action) {
        actions[actionId] = { plugin: entry.plugin, command: card.action.command, feedbackKind: "interact" };
      }
      if (secondaryActionId && card.secondaryAction) {
        actions[secondaryActionId] = { plugin: entry.plugin, command: card.secondaryAction.command, feedbackKind: "interact" };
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

    if (!dnd && !demoted && pref.hold && entry.hold && isSurfaceLive(entry.hold.expiresAt, now)) {
      nextExpiryAt = earliestExpiry(nextExpiryAt, entry.hold.expiresAt, now);
      holdReason ??= `plugin-surface.hold.${entry.plugin}`;
    }

    if (
      !dnd &&
      !demoted &&
      entry.reveal &&
      isSurfaceLive(entry.reveal.expiresAt, now) &&
      !options.dismissedReveals?.has(revealKeyOf({ plugin: entry.plugin, requestedAt: entry.reveal.requestedAt }))
    ) {
      const wantsForce = entry.reveal.force === true;
      const allowed = wantsForce ? pref.forceReveal : pref.reveal;
      if (allowed) {
        nextExpiryAt = earliestExpiry(nextExpiryAt, entry.reveal.expiresAt, now);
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
          nextExpiryAt = earliestExpiry(nextExpiryAt, entry.reveal.holdUntil, now);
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
    if (bestLine.command) {
      actions[SURFACE_LINE_ACTION] = {
        plugin: bestLine.plugin,
        command: bestLine.command,
        feedbackKind: activeReveal?.plugin === bestLine.plugin ? "action" : "interact",
      };
    }
    contributions.push(lineContribution);
  }
  if (activeReveal) {
    for (const [id, binding] of Object.entries(actions)) {
      if (binding.plugin === activeReveal.plugin) {
        actions[id] = { ...binding, feedbackKind: "action" };
      }
    }
  }
  if (bestGlow) {
    const { updatedAt: _updatedAt, lane: _lane, ...glow } = bestGlow;
    contributions.push(glow);
  }
  if (bestProgress) contributions.push(bestProgress.playback);
  contributions.push(...hoverCards);
  if (activeReveal) contributions.push({ kind: "reveal", reveal: activeReveal.mode, plugin: activeReveal.plugin });
  if (holdReason) contributions.push({ kind: "hold", reason: holdReason, recall: false });

  const ambient = mapAmbientSurfaceEntries(snapshot.plugins, prefs, {
    now,
    dnd,
    allowTint: options.allowTint,
    demotions: snapshot.demotions,
    pagesByPlugin: options.pagesByPlugin,
    ownedPagesByPlugin: options.ownedPagesByPlugin,
  });
  contributions.push(...ambient.contributions);
  Object.assign(actions, ambient.actions);
  nextExpiryAt = earliestExpiry(nextExpiryAt, ambient.nextExpiryAt, now);

  const interrupts = mapInterruptContributions(snapshot, prefs, {
    now,
    dnd,
    ownedPagesByPlugin: options.ownedPagesByPlugin,
    dismissedPageRequests: options.dismissedPageRequests,
  });
  contributions.push(...interrupts.contributions);
  Object.assign(actions, interrupts.actions);
  nextExpiryAt = earliestExpiry(nextExpiryAt, interrupts.nextExpiryAt, now);

  return {
    contributions,
    activeLine,
    activeTrail: ambient.activeTrail,
    sideRows: ambient.sideRows,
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
