import type { DesktopWidgetRect } from "../../features/desktop-widgets/types.ts";

export const CANVAS_FRAME_PAD = 96;
export const CANVAS_FRAME_MIN = 64;
export const CANVAS_SHRINK_DELAY_MS = 800;

export type CanvasFrame = { x: number; y: number; width: number; height: number };
export type CanvasFrameState = CanvasFrame & { workWidth: number; workHeight: number; workX?: number; workY?: number };
export type CanvasFramePlan = { now: CanvasFrame | null; later: CanvasFrame | null };

function finite(value: unknown): value is number {
  return typeof value === "number" && Number.isFinite(value);
}

export function fullCanvasFrame(work: { width: number; height: number }): CanvasFrame {
  return { x: 0, y: 0, width: work.width, height: work.height };
}

export function parseCanvasFrameState(value: unknown): CanvasFrameState | null {
  if (!value || typeof value !== "object") return null;
  const { x, y, width, height, workWidth, workHeight } = value as Record<string, unknown>;
  if (!finite(x) || !finite(y) || !finite(width) || !finite(height) || !finite(workWidth) || !finite(workHeight)) return null;
  if (width <= 0 || height <= 0 || workWidth <= 0 || workHeight <= 0) return null;
  const { workX, workY } = value as Record<string, unknown>;
  return { x, y, width, height, workWidth, workHeight, ...(finite(workX) && finite(workY) ? { workX, workY } : {}) };
}

function clampAxis(start: number, end: number, limit: number): [number, number] {
  const min = Math.min(CANVAS_FRAME_MIN, limit);
  const base = Math.max(0, Math.floor(start));
  const to = Math.min(limit, Math.max(Math.ceil(end), base + min));
  const from = Math.min(base, to - min);
  return [from, to];
}

export function desiredCanvasFrame(
  rects: readonly DesktopWidgetRect[],
  work: { width: number; height: number },
  pad = CANVAS_FRAME_PAD,
): CanvasFrame {
  if (rects.length === 0) {
    return { x: 0, y: 0, width: Math.min(CANVAS_FRAME_MIN, work.width), height: Math.min(CANVAS_FRAME_MIN, work.height) };
  }
  const left = Math.min(...rects.map((rect) => rect.x)) - pad;
  const top = Math.min(...rects.map((rect) => rect.y)) - pad;
  const right = Math.max(...rects.map((rect) => rect.x + rect.width)) + pad;
  const bottom = Math.max(...rects.map((rect) => rect.y + rect.height)) + pad;
  const [x, toX] = clampAxis(left, right, work.width);
  const [y, toY] = clampAxis(top, bottom, work.height);
  return { x, y, width: toX - x, height: toY - y };
}

export function frameContains(outer: CanvasFrame, inner: CanvasFrame): boolean {
  return (
    inner.x >= outer.x
    && inner.y >= outer.y
    && inner.x + inner.width <= outer.x + outer.width
    && inner.y + inner.height <= outer.y + outer.height
  );
}

export function unionCanvasFrames(a: CanvasFrame, b: CanvasFrame): CanvasFrame {
  const x = Math.min(a.x, b.x);
  const y = Math.min(a.y, b.y);
  return {
    x,
    y,
    width: Math.max(a.x + a.width, b.x + b.width) - x,
    height: Math.max(a.y + a.height, b.y + b.height) - y,
  };
}

export function sameCanvasFrame(a: CanvasFrame, b: CanvasFrame): boolean {
  return a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height;
}

export function planCanvasFrame(
  current: CanvasFrame,
  work: { width: number; height: number },
  rects: readonly DesktopWidgetRect[],
  expanded: boolean,
): CanvasFramePlan {
  const full = fullCanvasFrame(work);
  if (expanded) return { now: sameCanvasFrame(current, full) ? null : full, later: null };
  const desired = desiredCanvasFrame(rects, work);
  if (!frameContains(current, desired)) return { now: unionCanvasFrames(current, desired), later: desired };
  return { now: null, later: sameCanvasFrame(current, desired) ? null : desired };
}
