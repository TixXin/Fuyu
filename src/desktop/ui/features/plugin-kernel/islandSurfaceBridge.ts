import type {
  IslandSurfaceGlowTone,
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

export const SURFACE_LINE_ITEM = "plugin-kernel.surface-line";
export const SURFACE_LINE_ACTION = "plugin-kernel.surface-line.action";
export const SURFACE_CARD_ACTION_PREFIX = "plugin-surface:action:";
export const SURFACE_CARD_SECONDARY_PREFIX = "plugin-surface:secondary:";

const MAX_PLUGIN_LINE_PRIORITY = LINE_PRIORITY.agentInterjection - 2;
const MAX_PLUGIN_GLOW_PRIORITY = GLOW_PRIORITY.agentDone - 8;
const FIXED_PROGRESS_WINDOW_MS = 10_000_000;
const CARD_BASE_PRIORITY = 20;
const CARD_URGENT_PRIORITY = 38;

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
  command?: string;
  priority: number;
}

export interface SurfaceActionBinding {
  plugin: string;
  command: string;
}

export interface MappedIslandSurface {
  contributions: IslandContribution[];
  activeLine: ActivePluginSurfaceLine | null;
  actions: Readonly<Record<string, SurfaceActionBinding>>;
  nextExpiryAt: number | null;
}

function isLive(expiresAt: number | null | undefined, now: number): boolean {
  return expiresAt === null || expiresAt === undefined || expiresAt > now;
}

function earliest(current: number | null, candidate: number | null | undefined, now: number): number | null {
  if (candidate === null || candidate === undefined || candidate <= now) return current;
  return current === null ? candidate : Math.min(current, candidate);
}

function progressContribution(
  entry: IslandSurfacePluginState,
  now: number,
): IslandPlaybackContribution | null {
  const progress = entry.progress;
  if (!progress) return null;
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
  options: { now?: number; pagesByPlugin?: ReadonlyMap<string, string>; defaultPage?: string } = {},
): MappedIslandSurface {
  const now = options.now ?? Date.now();
  const defaultPage = options.defaultPage ?? "todo";
  if (!snapshot || !Array.isArray(snapshot.plugins) || snapshot.plugins.length === 0) {
    return { contributions: [], activeLine: null, actions: {}, nextExpiryAt: null };
  }

  let bestLine: (ActivePluginSurfaceLine & { updatedAt: number }) | null = null;
  let bestGlow: (IslandGlowContribution & { updatedAt: number }) | null = null;
  let bestProgress: { playback: IslandPlaybackContribution; updatedAt: number } | null = null;
  const hoverCards: IslandHoverCardContribution[] = [];
  const actions: Record<string, SurfaceActionBinding> = {};
  let revealActive = false;
  let holdReason: string | null = null;
  let nextExpiryAt: number | null = null;

  for (const entry of snapshot.plugins) {
    if (!entry || typeof entry.plugin !== "string" || !entry.plugin) continue;
    const pref = resolvedPluginSurfacePref(prefs, entry.plugin);

    if (pref.surface && entry.line && isLive(entry.line.expiresAt, now)) {
      nextExpiryAt = earliest(nextExpiryAt, entry.line.expiresAt, now);
      const priority = Math.min(MAX_PLUGIN_LINE_PRIORITY, Math.max(1, entry.line.priority));
      if (!bestLine || priority > bestLine.priority || (priority === bestLine.priority && entry.line.updatedAt > bestLine.updatedAt)) {
        bestLine = {
          plugin: entry.plugin,
          text: entry.line.text,
          ...(entry.line.icon ? { icon: entry.line.icon } : {}),
          ...(entry.line.command ? { command: entry.line.command } : {}),
          priority,
          updatedAt: entry.line.updatedAt,
        };
      }
    }

    if (pref.glow && entry.glow && isLive(entry.glow.expiresAt, now)) {
      nextExpiryAt = earliest(nextExpiryAt, entry.glow.expiresAt, now);
      const color = SURFACE_GLOW_COLORS[entry.glow.tone];
      if (color) {
        const priority = Math.min(MAX_PLUGIN_GLOW_PRIORITY, Math.max(1, entry.glow.priority));
        if (!bestGlow || priority > bestGlow.priority || (priority === bestGlow.priority && entry.glow.updatedAt > bestGlow.updatedAt)) {
          bestGlow = {
            kind: "glow",
            color,
            priority,
            reason: `plugin-surface.${entry.plugin}`,
            ...(entry.glow.pulse ? { pulse: true } : {}),
            updatedAt: entry.glow.updatedAt,
          };
        }
      }
    }

    if (pref.surface && entry.progress) {
      const playback = progressContribution(entry, now);
      if (playback && (!bestProgress || entry.progress.updatedAt > bestProgress.updatedAt)) {
        bestProgress = { playback, updatedAt: entry.progress.updatedAt };
      }
    }

    if (pref.surface && entry.hoverCard) {
      const card = entry.hoverCard;
      const actionId = card.action ? `${SURFACE_CARD_ACTION_PREFIX}${entry.plugin}` : undefined;
      const secondaryActionId = card.secondaryAction ? `${SURFACE_CARD_SECONDARY_PREFIX}${entry.plugin}` : undefined;
      if (actionId && card.action) {
        actions[actionId] = { plugin: entry.plugin, command: card.action.command };
      }
      if (secondaryActionId && card.secondaryAction) {
        actions[secondaryActionId] = { plugin: entry.plugin, command: card.secondaryAction.command };
      }
      hoverCards.push({
        kind: "hoverCard",
        id: `plugin-surface:${entry.plugin}`,
        category: "plugin",
        priority: card.urgent ? CARD_URGENT_PRIORITY : CARD_BASE_PRIORITY,
        ...(card.urgent ? { urgent: true } : {}),
        page: options.pagesByPlugin?.get(entry.plugin) ?? defaultPage,
        title: card.title,
        subtitle: card.subtitle,
        ...(card.badge ? { badge: card.badge } : {}),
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

    if (pref.reveal && entry.reveal && isLive(entry.reveal.expiresAt, now)) {
      nextExpiryAt = earliest(nextExpiryAt, entry.reveal.expiresAt, now);
      revealActive = true;
      if (entry.reveal.holdUntil > now) {
        nextExpiryAt = earliest(nextExpiryAt, entry.reveal.holdUntil, now);
        holdReason ??= `plugin-surface.${entry.plugin}`;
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
      ...(bestLine.command ? { command: bestLine.command } : {}),
      priority: bestLine.priority,
    };
    const lineContribution: IslandLineContribution = {
      kind: "line",
      item: SURFACE_LINE_ITEM,
      priority: bestLine.priority,
      measure: bestLine.text,
      label: bestLine.text,
      page: options.pagesByPlugin?.get(bestLine.plugin),
      ...(bestLine.command ? { action: SURFACE_LINE_ACTION } : {}),
    };
    if (bestLine.command) {
      actions[SURFACE_LINE_ACTION] = { plugin: bestLine.plugin, command: bestLine.command };
    }
    contributions.push(lineContribution);
  }
  if (bestGlow) {
    const { updatedAt: _updatedAt, ...glow } = bestGlow;
    contributions.push(glow);
  }
  if (bestProgress) contributions.push(bestProgress.playback);
  contributions.push(...hoverCards);
  if (revealActive) contributions.push({ kind: "reveal", reveal: "allowed" });
  if (holdReason) contributions.push({ kind: "hold", reason: holdReason });

  return { contributions, activeLine, actions, nextExpiryAt };
}
