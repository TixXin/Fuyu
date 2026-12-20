import type {
  IslandSurfaceDemotion,
  IslandSurfaceGlowTone,
  IslandSurfacePluginLane,
  IslandSurfacePluginState,
} from "@fuyu/plugin-services";
import { HEX_COLOR_PATTERN } from "../../utils/color.ts";
import {
  resolvedPluginSurfacePref,
  type PluginSurfacePrefsState,
} from "../../lib/plugin-surface-prefs/prefs.ts";
import {
  ISLAND_SIDE_ROW_HEIGHT,
  type IslandContribution,
} from "./islandContributions.ts";

export const SURFACE_TRAIL_ITEM = "plugin-kernel.surface-trail";
export const SURFACE_TRAIL_ACTION = "plugin-kernel.surface-trail.action";
export const SURFACE_SIDE_ROW_PREFIX = "plugin-surface:side:";
export const SURFACE_SIDE_ROW_ACTION_PREFIX = "plugin-surface:side-action:";

const AMBIENT_LANE_RANK: Readonly<Record<IslandSurfacePluginLane, number>> = Object.freeze({
  background: 0,
  active: 1,
  elevated: 2,
});

const BUILTIN_PAGE_SET = new Set([
  "settings",
  "todo",
  "calendar",
  "music",
  "clipboard",
  "shelf",
  "screenshots",
  "timer",
  "qq",
  "wechat",
  "agents",
  "translation",
  "fuyu",
  "search",
  "ask",
  "actions",
  "mail",
  "messages",
]);

export interface ActivePluginSurfaceTrail {
  plugin: string;
  icon: string;
  label: string;
  command: string;
  tone?: IslandSurfaceGlowTone;
}

export interface ActivePluginSurfaceSideRow {
  item: string;
  plugin: string;
  icon: string;
  text: string;
  label: string;
  command?: string;
  actionId?: string;
  page?: string;
  tone?: IslandSurfaceGlowTone;
}

export interface AmbientSurfaceAction {
  plugin: string;
  command: string;
  feedbackKind: "interact";
}

export interface MappedAmbientSurface {
  contributions: IslandContribution[];
  actions: Record<string, AmbientSurfaceAction>;
  activeTrail: ActivePluginSurfaceTrail | null;
  sideRows: ActivePluginSurfaceSideRow[];
  nextExpiryAt: number | null;
}

function isLive(expiresAt: number | null | undefined, now: number): boolean {
  return expiresAt === null || expiresAt === undefined || expiresAt > now;
}

function earliest(current: number | null, candidate: number | null | undefined, now: number): number | null {
  if (candidate === null || candidate === undefined || candidate <= now) return current;
  return current === null ? candidate : Math.min(current, candidate);
}

function resolveAmbientLane(
  raw: IslandSurfacePluginLane | undefined,
  elevatedAllowed: boolean,
  demotedOrDnd: boolean,
): IslandSurfacePluginLane {
  if (demotedOrDnd) return "background";
  if (raw === "elevated") return elevatedAllowed ? "elevated" : "active";
  if (raw === "background") return "background";
  return "active";
}

function beatsAmbientIncumbent(
  next: { plugin: string; lane: IslandSurfacePluginLane; claimedAt: number },
  current: { plugin: string; lane: IslandSurfacePluginLane; claimedAt: number } | null,
): boolean {
  if (!current) return true;
  const laneDelta = AMBIENT_LANE_RANK[next.lane] - AMBIENT_LANE_RANK[current.lane];
  if (laneDelta !== 0) return laneDelta > 0;
  if (next.claimedAt !== current.claimedAt) return next.claimedAt < current.claimedAt;
  return next.plugin < current.plugin;
}

export function collectOwnedPluginPages(
  pages: readonly { id: string; owner?: string; external?: boolean }[],
): {
  pagesByPlugin: Map<string, string>;
  ownedPagesByPlugin: Map<string, Set<string>>;
  ownedPagesPolicy: Record<string, string[]>;
} {
  const pagesByPlugin = new Map<string, string>();
  const ownedPagesByPlugin = new Map<string, Set<string>>();
  const ownedPagesPolicy: Record<string, string[]> = {};
  for (const entry of pages) {
    if (!entry.external || !entry.owner) continue;
    if (!pagesByPlugin.has(entry.owner)) pagesByPlugin.set(entry.owner, entry.id);
    let set = ownedPagesByPlugin.get(entry.owner);
    if (!set) ownedPagesByPlugin.set(entry.owner, (set = new Set()));
    set.add(entry.id);
    (ownedPagesPolicy[entry.owner] ??= []).push(entry.id);
  }
  return { pagesByPlugin, ownedPagesByPlugin, ownedPagesPolicy };
}

export function mapAmbientSurfaceEntries(
  plugins: readonly IslandSurfacePluginState[],
  prefs: PluginSurfacePrefsState,
  options: {
    now: number;
    dnd?: boolean;
    allowTint?: boolean;
    demotions?: Readonly<Record<string, IslandSurfaceDemotion>>;
    pagesByPlugin?: ReadonlyMap<string, string>;
    ownedPagesByPlugin?: ReadonlyMap<string, ReadonlySet<string>>;
  },
): MappedAmbientSurface {
  const { now, pagesByPlugin, ownedPagesByPlugin } = options;
  const dnd = options.dnd === true;
  const allowTint = options.allowTint !== false;
  const contributions: IslandContribution[] = [];
  const actions: Record<string, AmbientSurfaceAction> = {};
  const sideRows: ActivePluginSurfaceSideRow[] = [];
  let bestTrail: (ActivePluginSurfaceTrail & { lane: IslandSurfacePluginLane; claimedAt: number }) | null = null;
  let bestTint: { plugin: string; color: string; strength: number; lane: IslandSurfacePluginLane; claimedAt: number } | null = null;
  let nextExpiryAt: number | null = null;

  for (const entry of plugins) {
    if (!entry || typeof entry.plugin !== "string" || !entry.plugin) continue;
    const pref = resolvedPluginSurfacePref(prefs, entry.plugin);
    if (!pref.surface) continue;
    const demoted = Boolean(entry.demotion || prefs.demotions?.[entry.plugin] || options.demotions?.[entry.plugin]);
    const allowTone = !dnd && !demoted && pref.glow;

    if (entry.trail && isLive(entry.trail.expiresAt, now)) {
      nextExpiryAt = earliest(nextExpiryAt, entry.trail.expiresAt, now);
      const lane = resolveAmbientLane(entry.trail.lane, pref.elevated && !dnd, demoted || dnd);
      const claimedAt = entry.trail.claimedAt ?? entry.trail.updatedAt;
      const candidate = {
        plugin: entry.plugin,
        icon: entry.trail.icon,
        label: entry.trail.label,
        command: entry.trail.command,
        ...(allowTone && entry.trail.tone ? { tone: entry.trail.tone } : {}),
        lane,
        claimedAt,
      };
      if (beatsAmbientIncumbent(candidate, bestTrail)) bestTrail = candidate;
    }

    if (entry.sideRow && isLive(entry.sideRow.expiresAt, now)) {
      nextExpiryAt = earliest(nextExpiryAt, entry.sideRow.expiresAt, now);
      const item = `${SURFACE_SIDE_ROW_PREFIX}${entry.plugin}`;
      const actionId = entry.sideRow.command ? `${SURFACE_SIDE_ROW_ACTION_PREFIX}${entry.plugin}` : undefined;
      if (actionId && entry.sideRow.command) {
        actions[actionId] = { plugin: entry.plugin, command: entry.sideRow.command, feedbackKind: "interact" };
      }
      const ownPage = pagesByPlugin?.get(entry.plugin);
      sideRows.push({
        item,
        plugin: entry.plugin,
        icon: entry.sideRow.icon,
        text: entry.sideRow.text,
        label: entry.sideRow.label ?? entry.sideRow.text,
        ...(entry.sideRow.command ? { command: entry.sideRow.command } : {}),
        ...(actionId ? { actionId } : {}),
        ...(ownPage ? { page: ownPage } : {}),
        ...(allowTone && entry.sideRow.tone ? { tone: entry.sideRow.tone } : {}),
      });
      contributions.push({ kind: "side", item, height: ISLAND_SIDE_ROW_HEIGHT });
    }

    if (entry.badge && isLive(entry.badge.expiresAt, now)) {
      nextExpiryAt = earliest(nextExpiryAt, entry.badge.expiresAt, now);
      const target = entry.badge.page;
      const ownedSet = ownedPagesByPlugin?.get(entry.plugin);
      const ownsTarget = ownedSet ? ownedSet.has(target) : pagesByPlugin?.get(entry.plugin) === target;
      if (ownsTarget && !BUILTIN_PAGE_SET.has(target)) {
        contributions.push({
          kind: "badge",
          target,
          label: entry.badge.label ?? entry.badge.text ?? target,
          ...(entry.badge.text ? { text: entry.badge.text } : {}),
          ...(allowTone && entry.badge.tone ? { tone: entry.badge.tone } : {}),
        });
      }
    }

    if (
      allowTint &&
      !dnd &&
      !demoted &&
      pref.glow &&
      entry.tint &&
      isLive(entry.tint.expiresAt, now) &&
      HEX_COLOR_PATTERN.test(entry.tint.color)
    ) {
      nextExpiryAt = earliest(nextExpiryAt, entry.tint.expiresAt, now);
      const lane = resolveAmbientLane(entry.tint.lane, pref.elevated, false);
      const claimedAt = entry.tint.claimedAt ?? entry.tint.updatedAt;
      const candidate = {
        plugin: entry.plugin,
        color: entry.tint.color,
        strength: entry.tint.strength,
        lane,
        claimedAt,
      };
      if (beatsAmbientIncumbent(candidate, bestTint)) bestTint = candidate;
    }
  }

  let activeTrail: ActivePluginSurfaceTrail | null = null;
  if (bestTrail) {
    const { lane: _lane, claimedAt: _claimedAt, ...trail } = bestTrail;
    activeTrail = trail;
    actions[SURFACE_TRAIL_ACTION] = { plugin: trail.plugin, command: trail.command, feedbackKind: "interact" };
    contributions.push({ kind: "trail", item: SURFACE_TRAIL_ITEM });
  }

  if (bestTint) {
    contributions.push({
      kind: "style",
      tint: bestTint.color,
      tintStrength: bestTint.strength,
      tintSource: "surface",
    });
  }

  return { contributions, actions, activeTrail, sideRows, nextExpiryAt };
}
