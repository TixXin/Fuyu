import type {
  IslandSurfaceBannerAction,
  IslandSurfaceBannerGrow,
  IslandSurfaceGlowTone,
  IslandSurfaceSnapshot,
  IslandSurfaceStatusState,
  IslandSurfaceWingSlot,
} from "@fuyu/plugin-services";
import {
  resolvedPluginSurfacePref,
  type PluginSurfacePrefsState,
} from "../../lib/plugin-surface-prefs/prefs.ts";
import type {
  IslandContribution,
  IslandSummaryGrow,
} from "./islandContributions.ts";
import { pageRequestKeyOf } from "./islandSurfaceDismiss.ts";

export { pageRequestKeyOf };

export const SURFACE_BANNER_ITEM = "plugin-kernel.surface-banner";
export const SURFACE_BANNER_ACTION_PREFIX = "plugin-surface:banner-action:";
export const SURFACE_WINGS_ITEM = "plugin-kernel.surface-wings";

export const SURFACE_BANNER_GROW_SIZE: Readonly<Record<IslandSurfaceBannerGrow, IslandSummaryGrow | null>> = Object.freeze({
  compact: null,
  medium: Object.freeze({ width: 80, height: 56 }),
  large: Object.freeze({ width: 140, height: 84 }),
});

const STATUS_TIER: Readonly<Record<IslandSurfaceStatusState, number>> = Object.freeze({
  idle: 1,
  running: 2,
  waiting: 3,
  attention: 3,
});

const FORBIDDEN_INTERRUPT_ICON_SET = new Set([
  "volume",
  "volume-2",
  "volume-x",
  "mute",
  "brightness",
  "lock",
  "unlock",
  "caps-lock",
  "battery",
  "battery-low",
  "bluetooth",
  "wifi",
  "mic",
  "microphone",
  "camera",
  "bell",
  "calendar",
  "music",
  "bot",
  "agent",
  "message",
  "mail",
]);

const MAX_PLUGIN_STATUS_PRIORITY = 79;

export interface ActivePluginSurfaceBanner {
  plugin: string;
  sourceName: string;
  id: string;
  title: string;
  body?: string;
  icon?: string;
  tone: IslandSurfaceGlowTone;
  grow: IslandSurfaceBannerGrow;
  actions: readonly (Required<IslandSurfaceBannerAction> & { actionId: string })[];
  updatedAt: number;
  expiresAt: number;
}

export interface ActivePluginSurfaceWings {
  plugin: string;
  sourceName: string;
  left?: IslandSurfaceWingSlot;
  right?: IslandSurfaceWingSlot;
  label?: string;
  updatedAt: number;
  expiresAt: number;
}

export interface ActivePluginPageRequest {
  plugin: string;
  sourceName: string;
  page: string;
  urgent: boolean;
  reason?: string;
  updatedAt: number;
  expiresAt: number;
}

export interface ActivePluginSurfaceStatus {
  plugin: string;
  sourceName: string;
  state: IslandSurfaceStatusState;
  label: string;
  priority: number;
  blink: boolean;
  claimedAt: number;
  updatedAt: number;
  expiresAt: number;
}

export interface MappedInterrupts {
  contributions: IslandContribution[];
  actions: Record<string, { plugin: string; command: string }>;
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

function sanitizeInterruptIcon(icon?: string): string | undefined {
  if (!icon) return undefined;
  return FORBIDDEN_INTERRUPT_ICON_SET.has(icon.toLowerCase()) ? undefined : icon;
}

function sanitizeWingSlot(slot?: IslandSurfaceWingSlot): IslandSurfaceWingSlot | undefined {
  if (!slot) return undefined;
  const icon = sanitizeInterruptIcon(slot.icon);
  if (!icon && !slot.text) return undefined;
  return {
    ...(icon ? { icon } : {}),
    ...(slot.text ? { text: slot.text } : {}),
    ...(slot.tone ? { tone: slot.tone } : {}),
  };
}

function formatStatusLabel(sourceName: string, label: string): string {
  return label.startsWith(`${sourceName} · `) ? label : `${sourceName} · ${label}`;
}

function beatsStatus(next: ActivePluginSurfaceStatus, current: ActivePluginSurfaceStatus | null): boolean {
  if (!current) return true;
  const tierDelta = (STATUS_TIER[next.state] ?? 0) - (STATUS_TIER[current.state] ?? 0);
  if (tierDelta !== 0) return tierDelta > 0;
  if (next.priority !== current.priority) return next.priority > current.priority;
  return next.claimedAt < current.claimedAt;
}

export function mapInterruptContributions(
  snapshot: IslandSurfaceSnapshot,
  prefs: PluginSurfacePrefsState,
  options: {
    now: number;
    dnd: boolean;
    ownedPagesByPlugin?: ReadonlyMap<string, ReadonlySet<string>>;
    dismissedPageRequests?: ReadonlySet<string>;
  },
): MappedInterrupts {
  const { now, dnd, ownedPagesByPlugin, dismissedPageRequests } = options;
  let bestBanner: ActivePluginSurfaceBanner | null = null;
  let bestWings: ActivePluginSurfaceWings | null = null;
  let bestPageRequest: ActivePluginPageRequest | null = null;
  let bestStatus: ActivePluginSurfaceStatus | null = null;
  let nextExpiryAt: number | null = null;
  const contributions: IslandContribution[] = [];
  const actions: Record<string, { plugin: string; command: string }> = {};

  for (const entry of snapshot.plugins) {
    if (!entry || typeof entry.plugin !== "string" || !entry.plugin) continue;
    const pref = resolvedPluginSurfacePref(prefs, entry.plugin);
    const demoted = Boolean(entry.demotion || prefs.demotions?.[entry.plugin] || snapshot.demotions?.[entry.plugin]);
    const sourceName = entry.plugin;

    if (!dnd && !demoted && pref.surface && entry.banner && isLive(entry.banner.expiresAt, now)) {
      nextExpiryAt = earliest(nextExpiryAt, entry.banner.expiresAt, now);
      if (!bestBanner || entry.banner.updatedAt < bestBanner.updatedAt) {
        const icon = sanitizeInterruptIcon(entry.banner.icon);
        bestBanner = {
          plugin: entry.plugin,
          sourceName,
          id: entry.banner.id,
          title: entry.banner.title,
          ...(entry.banner.body ? { body: entry.banner.body } : {}),
          ...(icon ? { icon } : {}),
          tone: entry.banner.tone,
          grow: entry.banner.grow,
          actions: entry.banner.actions.slice(0, 2).map((act, index) => ({
            ...act,
            actionId: `${SURFACE_BANNER_ACTION_PREFIX}${index}`,
          })),
          updatedAt: entry.banner.updatedAt,
          expiresAt: entry.banner.expiresAt,
        };
      }
    }

    if (!dnd && !demoted && pref.surface && entry.wings && isLive(entry.wings.expiresAt, now)) {
      const left = sanitizeWingSlot(entry.wings.left);
      const right = sanitizeWingSlot(entry.wings.right);
      if (left || right) {
        nextExpiryAt = earliest(nextExpiryAt, entry.wings.expiresAt, now);
        if (!bestWings || entry.wings.updatedAt < bestWings.updatedAt) {
          bestWings = {
            plugin: entry.plugin,
            sourceName,
            ...(left ? { left } : {}),
            ...(right ? { right } : {}),
            ...(entry.wings.label ? { label: entry.wings.label } : {}),
            updatedAt: entry.wings.updatedAt,
            expiresAt: entry.wings.expiresAt,
          };
        }
      }
    }

    if (!dnd && !demoted && pref.surface && entry.pageRequest && isLive(entry.pageRequest.expiresAt, now)) {
      const req = entry.pageRequest;
      const owned = ownedPagesByPlugin?.get(entry.plugin);
      const allowedPage = owned !== undefined && owned.has(req.page);
      const allowedTier = req.urgent ? pref.urgentPage : true;
      const dismissed = dismissedPageRequests?.has(pageRequestKeyOf({ plugin: entry.plugin, updatedAt: req.updatedAt }));
      if (allowedPage && allowedTier && !dismissed) {
        nextExpiryAt = earliest(nextExpiryAt, req.expiresAt, now);
        const candidate: ActivePluginPageRequest = {
          plugin: entry.plugin,
          sourceName,
          page: req.page,
          urgent: req.urgent,
          ...(req.reason ? { reason: req.reason } : {}),
          updatedAt: req.updatedAt,
          expiresAt: req.expiresAt,
        };
        if (
          !bestPageRequest ||
          (candidate.urgent && !bestPageRequest.urgent) ||
          (candidate.urgent === bestPageRequest.urgent && candidate.updatedAt < bestPageRequest.updatedAt)
        ) {
          bestPageRequest = candidate;
        }
      }
    }

    if (!dnd && !demoted && pref.surface && pref.status && entry.status && isLive(entry.status.expiresAt, now)) {
      nextExpiryAt = earliest(nextExpiryAt, entry.status.expiresAt, now);
      const priority = Math.min(MAX_PLUGIN_STATUS_PRIORITY, Math.max(1, Math.round(entry.status.priority)));
      const blink = pref.elevated && entry.status.blink === true;
      const candidate: ActivePluginSurfaceStatus = {
        plugin: entry.plugin,
        sourceName,
        state: entry.status.state,
        label: formatStatusLabel(sourceName, entry.status.label),
        priority,
        blink,
        claimedAt: entry.status.claimedAt ?? entry.status.updatedAt,
        updatedAt: entry.status.updatedAt,
        expiresAt: entry.status.expiresAt,
      };
      if (beatsStatus(candidate, bestStatus)) bestStatus = candidate;
    }
  }

  if (bestBanner) {
    for (const act of bestBanner.actions) {
      actions[act.actionId] = { plugin: bestBanner.plugin, command: act.command, feedbackKind: "action" };
    }
    const grow = SURFACE_BANNER_GROW_SIZE[bestBanner.grow] ?? null;
    const measure = `${bestBanner.sourceName} ${bestBanner.title}${bestBanner.body ? ` ${bestBanner.body}` : ""}`.slice(0, 64);
    contributions.push({
      kind: "notice",
      item: SURFACE_BANNER_ITEM,
      measure,
      ...(grow ? { grow } : {}),
    });
  }

  if (bestWings) {
    contributions.push({ kind: "alert", item: SURFACE_WINGS_ITEM });
  }

  if (bestPageRequest) {
    contributions.push({
      kind: "popup",
      page: bestPageRequest.page,
      open: bestPageRequest.urgent,
      urgent: bestPageRequest.urgent,
      ...(bestPageRequest.reason ? { label: bestPageRequest.reason } : {}),
    });
    if (!bestPageRequest.urgent) {
      contributions.push({
        kind: "badge",
        target: bestPageRequest.page,
        label: bestPageRequest.reason ?? bestPageRequest.sourceName,
      });
    }
  }

  if (bestStatus) {
    contributions.push({
      kind: "status",
      state: bestStatus.state,
      label: bestStatus.label,
      priority: bestStatus.priority,
      plugin: bestStatus.plugin,
      ...(bestStatus.blink ? { blink: true } : {}),
    });
  }

  return {
    contributions,
    actions,
    activeBanner: bestBanner,
    activeWings: bestWings,
    activePageRequest: bestPageRequest,
    activeStatus: bestStatus,
    nextExpiryAt,
  };
}
