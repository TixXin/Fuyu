import {
  DESKTOP_CANVAS_MARGIN,
  DESKTOP_GRID_STEP,
  MAX_DESKTOP_HEIGHT,
  MAX_DESKTOP_WIDTH,
  MIN_DESKTOP_HEIGHT,
  MIN_DESKTOP_WIDTH,
} from "./constants.ts";
import type { DesktopWidgetRect, DesktopWidgetsSettings } from "./types.ts";

export type DesktopResizeDirection = "n" | "s" | "e" | "w" | "ne" | "nw" | "se" | "sw";

export const DESKTOP_RESIZE_DIRECTIONS: readonly DesktopResizeDirection[] = [
  "n",
  "s",
  "e",
  "w",
  "ne",
  "nw",
  "se",
  "sw",
];

export type DesktopResizeBounds = {
  minWidth?: number;
  minHeight?: number;
  maxWidth?: number;
  maxHeight?: number;
  step?: number;
};

function resolveStep(bounds?: DesktopResizeBounds): number {
  const raw = bounds?.step;
  return typeof raw === "number" && Number.isFinite(raw) && raw >= 1 ? Math.round(raw) : DESKTOP_GRID_STEP;
}

function resolveBounds(bounds?: DesktopResizeBounds) {
  const minW = Math.max(MIN_DESKTOP_WIDTH, Math.min(MAX_DESKTOP_WIDTH, bounds?.minWidth ?? MIN_DESKTOP_WIDTH));
  const maxW = Math.max(minW, Math.min(MAX_DESKTOP_WIDTH, bounds?.maxWidth ?? MAX_DESKTOP_WIDTH));
  const minH = Math.max(MIN_DESKTOP_HEIGHT, Math.min(MAX_DESKTOP_HEIGHT, bounds?.minHeight ?? MIN_DESKTOP_HEIGHT));
  const maxH = Math.max(minH, Math.min(MAX_DESKTOP_HEIGHT, bounds?.maxHeight ?? MAX_DESKTOP_HEIGHT));
  return { minW, maxW, minH, maxH, step: resolveStep(bounds) };
}

function quantize(value: number, step: number, snap: boolean): number {
  if (!Number.isFinite(value)) return 0;
  return snap ? Math.round(value / step) * step : Math.round(value);
}

function floorStep(value: number, step: number, snap: boolean): number {
  if (!Number.isFinite(value)) return 0;
  return snap ? Math.floor(value / step) * step : Math.floor(value);
}

function clampAxis(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value));
}

export function computeResizedRect(
  origin: DesktopWidgetRect,
  dir: DesktopResizeDirection,
  dx: number,
  dy: number,
  viewport: { width: number; height: number },
  bounds?: DesktopResizeBounds,
  options?: { snap?: boolean },
): DesktopWidgetRect {
  const snap = options?.snap !== false;
  const { minW, maxW, minH, maxH, step } = resolveBounds(bounds);
  const safeCanvasW = Number.isFinite(viewport.width) && viewport.width > 0 ? viewport.width : 1280;
  const safeCanvasH = Number.isFinite(viewport.height) && viewport.height > 0 ? viewport.height : 800;
  const safeDx = Number.isFinite(dx) ? dx : 0;
  const safeDy = Number.isFinite(dy) ? dy : 0;

  let x = origin.x;
  let y = origin.y;
  let width = origin.width;
  let height = origin.height;

  const hasE = dir === "e" || dir === "ne" || dir === "se";
  const hasW = dir === "w" || dir === "nw" || dir === "sw";
  const hasS = dir === "s" || dir === "se" || dir === "sw";
  const hasN = dir === "n" || dir === "ne" || dir === "nw";

  if (hasE) {
    const availW = floorStep(safeCanvasW - DESKTOP_CANVAS_MARGIN - origin.x, step, snap);
    const effMaxW = Math.max(minW, Math.min(maxW, availW));
    width = clampAxis(quantize(origin.width + safeDx, step, snap), minW, effMaxW);
  } else if (hasW) {
    const right = origin.x + origin.width;
    const availW = floorStep(right - DESKTOP_CANVAS_MARGIN, step, snap);
    const effMaxW = Math.max(minW, Math.min(maxW, availW));
    width = clampAxis(quantize(origin.width - safeDx, step, snap), minW, effMaxW);
    x = Math.max(DESKTOP_CANVAS_MARGIN, right - width);
  }

  if (hasS) {
    const availH = floorStep(safeCanvasH - DESKTOP_CANVAS_MARGIN - origin.y, step, snap);
    const effMaxH = Math.max(minH, Math.min(maxH, availH));
    height = clampAxis(quantize(origin.height + safeDy, step, snap), minH, effMaxH);
  } else if (hasN) {
    const bottom = origin.y + origin.height;
    const availH = floorStep(bottom - DESKTOP_CANVAS_MARGIN, step, snap);
    const effMaxH = Math.max(minH, Math.min(maxH, availH));
    height = clampAxis(quantize(origin.height - safeDy, step, snap), minH, effMaxH);
    y = Math.max(DESKTOP_CANVAS_MARGIN, bottom - height);
  }

  return { x, y, width, height };
}

export function updateDesktopWidgetRect(
  settings: DesktopWidgetsSettings,
  instanceId: string,
  rect: DesktopWidgetRect,
  canvasWidth: number,
  canvasHeight: number,
  bounds?: DesktopResizeBounds,
): DesktopWidgetsSettings {
  const { minW, maxW, minH, maxH, step } = resolveBounds(bounds);
  const safeCanvasW = Number.isFinite(canvasWidth) && canvasWidth > 0 ? canvasWidth : 1280;
  const safeCanvasH = Number.isFinite(canvasHeight) && canvasHeight > 0 ? canvasHeight : 800;
  const nextW = clampAxis(quantize(rect.width, step, true), minW, maxW);
  const nextH = clampAxis(quantize(rect.height, step, true), minH, maxH);
  const maxX = Math.max(DESKTOP_CANVAS_MARGIN, safeCanvasW - nextW - DESKTOP_CANVAS_MARGIN);
  const maxY = Math.max(DESKTOP_CANVAS_MARGIN, safeCanvasH - nextH - DESKTOP_CANVAS_MARGIN);
  const nextX = clampAxis(quantize(rect.x, step, true), DESKTOP_CANVAS_MARGIN, maxX);
  const nextY = clampAxis(quantize(rect.y, step, true), DESKTOP_CANVAS_MARGIN, maxY);

  return {
    ...settings,
    widgets: settings.widgets.map((item) => {
      if (item.id !== instanceId) return item;
      const { fresh: _fresh, ...rest } = item;
      return { ...rest, x: nextX, y: nextY, width: nextW, height: nextH };
    }),
  };
}
