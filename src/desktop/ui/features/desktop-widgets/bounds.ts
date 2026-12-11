import { arrangeDesktopRect } from "./arrange.ts";
import { DESKTOP_GRID_STEP, MAX_DESKTOP_HEIGHT, MAX_DESKTOP_WIDTH, MIN_DESKTOP_HEIGHT, MIN_DESKTOP_WIDTH } from "./constants.ts";
import type { DesktopResizeBounds } from "./resize.ts";
import type { DesktopWidgetRect } from "./types.ts";

export const DESKTOP_BOUNDS_PERMISSION = "desktop:bounds";
export const DESKTOP_BOUNDS_RATE_LIMIT = 10;
export const DESKTOP_BOUNDS_RATE_WINDOW_MS = 10_000;
export const DESKTOP_ANCHOR_INSET = 32;

export type DesktopWidgetAnchor = "top-right" | "top-left" | "bottom-right" | "bottom-left" | "center";
export type DesktopBoundsReason = "locked" | "rate-limited" | "overlap-rejected" | "clamped" | "permission-undeclared";
export type DesktopBoundsPatch = { x?: number; y?: number; width?: number; height?: number };
export type DesktopBoundsResult = { applied: boolean; reason?: DesktopBoundsReason; rect: DesktopWidgetRect };

type Canvas = { width: number; height: number };

export function createBoundsRateLimiter(limit = DESKTOP_BOUNDS_RATE_LIMIT, windowMs = DESKTOP_BOUNDS_RATE_WINDOW_MS) {
  const hits = new Map<string, number[]>();
  return {
    take(id: string, now: number): boolean {
      const recent = (hits.get(id) ?? []).filter((at) => now - at < windowMs);
      if (recent.length >= limit) {
        hits.set(id, recent);
        return false;
      }
      recent.push(now);
      hits.set(id, recent);
      return true;
    },
  };
}

function finite(value: unknown): value is number {
  return typeof value === "number" && Number.isFinite(value);
}

function clampSize(value: number, step: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, Math.round(value / step) * step));
}

export function fitDesktopDimensions(
  wanted: { width: number; height: number },
  bounds: DesktopResizeBounds | null | undefined,
): { width: number; height: number } {
  const step = finite(bounds?.step) && bounds.step >= 1 ? Math.round(bounds.step) : DESKTOP_GRID_STEP;
  const minW = Math.max(MIN_DESKTOP_WIDTH, bounds?.minWidth ?? MIN_DESKTOP_WIDTH);
  const maxW = Math.max(minW, Math.min(MAX_DESKTOP_WIDTH, bounds?.maxWidth ?? MAX_DESKTOP_WIDTH));
  const minH = Math.max(MIN_DESKTOP_HEIGHT, bounds?.minHeight ?? MIN_DESKTOP_HEIGHT);
  const maxH = Math.max(minH, Math.min(MAX_DESKTOP_HEIGHT, bounds?.maxHeight ?? MAX_DESKTOP_HEIGHT));
  return { width: clampSize(wanted.width, step, minW, maxW), height: clampSize(wanted.height, step, minH, maxH) };
}

const grid = (value: number) => Math.round(value / DESKTOP_GRID_STEP) * DESKTOP_GRID_STEP;

export function anchoredDesktopPosition(
  anchor: DesktopWidgetAnchor,
  size: { width: number; height: number },
  canvas: Canvas,
): { x: number; y: number } {
  const right = canvas.width - size.width - DESKTOP_ANCHOR_INSET;
  const bottom = canvas.height - size.height - DESKTOP_ANCHOR_INSET;
  switch (anchor) {
    case "top-left":
      return { x: DESKTOP_ANCHOR_INSET, y: DESKTOP_ANCHOR_INSET };
    case "bottom-left":
      return { x: DESKTOP_ANCHOR_INSET, y: grid(bottom) };
    case "bottom-right":
      return { x: grid(right), y: grid(bottom) };
    case "center":
      return { x: grid((canvas.width - size.width) / 2), y: grid((canvas.height - size.height) / 2) };
    default:
      return { x: grid(right), y: DESKTOP_ANCHOR_INSET };
  }
}

export function initialDesktopRect({
  current,
  defaultDimensions,
  defaultAnchor,
  bounds,
  others,
  canvas,
}: {
  current: DesktopWidgetRect;
  defaultDimensions?: { width: number; height: number };
  defaultAnchor?: DesktopWidgetAnchor;
  bounds?: DesktopResizeBounds | null;
  others: readonly DesktopWidgetRect[];
  canvas: Canvas;
}): DesktopWidgetRect {
  const size = defaultDimensions && finite(defaultDimensions.width) && finite(defaultDimensions.height)
    ? fitDesktopDimensions(defaultDimensions, bounds)
    : { width: current.width, height: current.height };
  const pos = defaultAnchor ? anchoredDesktopPosition(defaultAnchor, size, canvas) : { x: current.x, y: current.y };
  const desired = { ...pos, ...size };
  const arranged = arrangeDesktopRect(desired, others, canvas, { snap: false });
  return arranged.rejected ? desired : arranged.rect;
}

export function resolveDesktopBoundsRequest({
  current,
  patch,
  others,
  canvas,
  bounds,
  permitted,
  locked,
  allowed,
}: {
  current: DesktopWidgetRect;
  patch: DesktopBoundsPatch;
  others: readonly DesktopWidgetRect[];
  canvas: Canvas;
  bounds: DesktopResizeBounds | null;
  permitted: boolean;
  locked: boolean;
  allowed: () => boolean;
}): DesktopBoundsResult {
  if (!permitted) return { applied: false, reason: "permission-undeclared", rect: current };
  if (locked) return { applied: false, reason: "locked", rect: current };
  if (!allowed()) return { applied: false, reason: "rate-limited", rect: current };
  const asked = {
    x: finite(patch?.x) ? patch.x : current.x,
    y: finite(patch?.y) ? patch.y : current.y,
    width: finite(patch?.width) ? patch.width : current.width,
    height: finite(patch?.height) ? patch.height : current.height,
  };
  const size = bounds ? fitDesktopDimensions(asked, bounds) : { width: current.width, height: current.height };
  const desired = { x: grid(asked.x), y: grid(asked.y), ...size };
  const arranged = arrangeDesktopRect(desired, others, canvas, { origin: current, snap: false });
  if (arranged.rejected) return { applied: false, reason: "overlap-rejected", rect: current };
  const rect = arranged.rect;
  const exact = rect.x === asked.x && rect.y === asked.y && rect.width === asked.width && rect.height === asked.height;
  return exact ? { applied: true, rect } : { applied: true, reason: "clamped", rect };
}
