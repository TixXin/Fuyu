import { clampDesktopWidgetPosition } from "../../features/desktop-widgets/model.ts";
import type { DesktopWidgetSize } from "../../features/desktop-widgets/types.ts";
import type { CanvasFrame } from "./canvasFrame.ts";

export type DesktopCursorTarget = {
  monitorKey: string;
  logicalX: number;
  logicalY: number;
  workWidth: number;
  workHeight: number;
};

export function stagePointFromClient(
  clientX: number,
  clientY: number,
  stageRect: { left: number; top: number } | null | undefined,
): { x: number; y: number } {
  if (!stageRect || !Number.isFinite(stageRect.left) || !Number.isFinite(stageRect.top)) {
    return { x: clientX, y: clientY };
  }
  return { x: clientX - stageRect.left, y: clientY - stageRect.top };
}

export function isPointOutsideViewport(
  point: { x: number; y: number },
  viewport: { width: number; height: number },
): boolean {
  return point.x < 0 || point.y < 0 || point.x > viewport.width || point.y > viewport.height;
}

export function resolveCrossMonitorDrop(
  target: DesktopCursorTarget,
  grabOffset: { x: number; y: number },
  card: { size: DesktopWidgetSize; width?: number; height?: number },
): { monitorKey: string; x: number; y: number } {
  const clamped = clampDesktopWidgetPosition(
    target.logicalX - grabOffset.x,
    target.logicalY - grabOffset.y,
    card.size,
    target.workWidth,
    target.workHeight,
    card,
  );
  return { monitorKey: target.monitorKey, x: clamped.x, y: clamped.y };
}

export function resolveResizeStageOffset(
  pending: CanvasFrame | null,
  innerWidth: number,
  innerHeight: number,
  pixelRatio: number,
): { left: number; top: number } | null {
  if (!pending) return null;
  if (Math.abs(innerWidth - pending.width) > 2 || Math.abs(innerHeight - pending.height) > 2) {
    return null;
  }
  const ratio = Number.isFinite(pixelRatio) && pixelRatio > 0 ? pixelRatio : 1;
  const onPixel = (start: number) => -(Math.round(Math.floor(start) * ratio) / ratio);
  return { left: onPixel(pending.x), top: onPixel(pending.y) };
}
