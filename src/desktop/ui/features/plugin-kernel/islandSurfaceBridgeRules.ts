import type {
  IslandSurfaceGlowLane,
  IslandSurfaceGlowTone,
  IslandSurfacePluginLane,
  IslandSurfacePluginState,
} from "@fuyu/plugin-services";
import {
  GLOW_PRIORITY,
  LINE_PRIORITY,
  type IslandPlaybackContribution,
} from "./islandContributions.ts";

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
const RASTER_DATA_IMAGE_RE = /^data:image\/(?:png|jpeg|jpg|gif|webp|avif);base64,[A-Za-z0-9+/=]+$/i;
const ENCODED_TRAVERSAL_RE = /%(?:2e|2f|5c|00|25)/i;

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

export function isSurfaceLive(expiresAt: number | null | undefined, now: number): boolean {
  return expiresAt === null || expiresAt === undefined || expiresAt > now;
}

export function earliestExpiry(current: number | null, candidate: number | null | undefined, now: number): number | null {
  if (candidate === null || candidate === undefined || candidate <= now) return current;
  return current === null ? candidate : Math.min(current, candidate);
}

export function resolveBridgeLineLane(
  entry: NonNullable<IslandSurfacePluginState["line"]>,
  elevatedAllowed: boolean,
  demoted: boolean,
): IslandSurfacePluginLane {
  if (demoted) return "background";
  const requested = entry.lane ?? (entry.level === "ambient" ? "background" : entry.level === "elevated" ? "elevated" : "active");
  if (requested === "elevated") return elevatedAllowed ? "elevated" : "active";
  return requested === "background" ? "background" : "active";
}

export function clampBridgeLinePriority(lane: IslandSurfacePluginLane, raw: number): number {
  const value = Number.isFinite(raw) ? Math.round(raw) : 25;
  if (lane === "background") return Math.min(MAX_BACKGROUND_LINE_PRIORITY, Math.max(1, value));
  if (lane === "elevated") return Math.min(MAX_ELEVATED_LINE_PRIORITY, Math.max(MIN_ELEVATED_LINE_PRIORITY, value));
  return Math.min(MAX_ACTIVE_LINE_PRIORITY, Math.max(MIN_ACTIVE_LINE_PRIORITY, value));
}

export function resolveBridgeGlowLane(entry: NonNullable<IslandSurfacePluginState["glow"]>, elevatedAllowed: boolean): IslandSurfaceGlowLane {
  return entry.lane === "elevated" && elevatedAllowed ? "elevated" : "active";
}

export function clampBridgeGlowPriority(lane: IslandSurfaceGlowLane, raw: number): number {
  const value = Number.isFinite(raw) ? Math.round(raw) : MIN_ACTIVE_GLOW_PRIORITY;
  if (lane === "elevated") return Math.min(MAX_ELEVATED_GLOW_PRIORITY, Math.max(MIN_ELEVATED_GLOW_PRIORITY, value));
  return Math.min(MAX_ACTIVE_GLOW_PRIORITY, Math.max(MIN_ACTIVE_GLOW_PRIORITY, value));
}

export function beatsSurfaceCandidate(
  next: { lane: IslandSurfacePluginLane; priority: number; updatedAt: number },
  current: { lane: IslandSurfacePluginLane; priority: number; updatedAt: number } | null,
): boolean {
  if (!current) return true;
  const laneDelta = LANE_RANK[next.lane] - LANE_RANK[current.lane];
  if (laneDelta !== 0) return laneDelta > 0;
  if (next.updatedAt !== current.updatedAt) return next.updatedAt > current.updatedAt;
  return next.priority > current.priority;
}

export function isSafeSurfaceCoverUrl(cover: string | undefined | null, plugin: string): string | undefined {
  if (typeof cover !== "string") return undefined;
  const trimmed = cover.trim();
  if (!trimmed || /[\r\n\0]/.test(trimmed)) return undefined;
  if (RASTER_DATA_IMAGE_RE.test(trimmed)) return trimmed;
  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return undefined;
  }
  if (parsed.username || parsed.password) return undefined;
  if (parsed.protocol === "https:") return trimmed;
  const isPluginHost =
    (parsed.protocol === "fuyu-plugin:" && parsed.hostname === "localhost") ||
    (parsed.protocol === "http:" && parsed.hostname === "fuyu-plugin.localhost");
  if (isPluginHost) {
    const rawPath = parsed.pathname;
    if (ENCODED_TRAVERSAL_RE.test(rawPath)) return undefined;
    let decoded: string;
    try {
      decoded = decodeURIComponent(rawPath);
    } catch {
      return undefined;
    }
    for (const path of [rawPath, decoded]) {
      if (path.includes("\\") || path.includes("\0")) return undefined;
      if (path.split("/").some((part) => part === ".." || part === ".")) return undefined;
    }
    const prefix = `/packages/${plugin}/`;
    if (rawPath.startsWith(prefix) && decoded.startsWith(prefix) && decoded.length > prefix.length) return trimmed;
  }
  return undefined;
}

export function buildProgressContribution(entry: IslandSurfacePluginState, now: number): IslandPlaybackContribution | null {
  const progress = entry.progress;
  if (!progress || !isSurfaceLive(progress.expiresAt, now)) return null;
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
