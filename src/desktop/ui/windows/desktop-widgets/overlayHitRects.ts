import type { DesktopWidgetRect } from "../../features/desktop-widgets/types";

export const HIT_OVERLAY_SELECTOR = ".fuyu-ui-portal, [data-fuyu-hit-overlay]";
export const HIT_OVERLAY_ATTRIBUTES = ["class", "style", "hidden", "data-fuyu-hit-overlay"];
const CAPTURE_SELECTOR = ".fuyu-ui-layer, .fuyu-ui-dialog-backdrop, [data-fuyu-hit-overlay='capture']";

type Box = { left: number; top: number; width: number; height: number };
type Viewport = { width: number; height: number };

export interface MeasurableElement {
  getBoundingClientRect(): Box;
  readonly children: ArrayLike<MeasurableElement>;
  matches(selector: string): boolean;
}

export interface OverlayScope {
  querySelectorAll(selector: string): ArrayLike<MeasurableElement>;
}

export interface OverlayHits {
  rects: DesktopWidgetRect[];
  capture: boolean;
}

function visibleRect(box: Box, viewport: Viewport): DesktopWidgetRect | null {
  const left = Math.max(0, box.left);
  const top = Math.max(0, box.top);
  const right = Math.min(viewport.width, box.left + box.width);
  const bottom = Math.min(viewport.height, box.top + box.height);
  if (!(right > left && bottom > top)) return null;
  return { x: left, y: top, width: right - left, height: bottom - top };
}

export function measureOverlayHits(scope: OverlayScope, viewport: Viewport): OverlayHits {
  const rects: DesktopWidgetRect[] = [];
  let capture = false;
  for (const overlay of Array.from(scope.querySelectorAll(HIT_OVERLAY_SELECTOR))) {
    for (const node of [overlay, ...Array.from(overlay.children)]) {
      const rect = visibleRect(node.getBoundingClientRect(), viewport);
      if (!rect) continue;
      rects.push(rect);
      if (node.matches(CAPTURE_SELECTOR)) capture = true;
    }
  }
  return { rects, capture };
}

export function combineHitRects(
  cardRects: readonly DesktopWidgetRect[],
  hits: OverlayHits,
  viewport: Viewport,
): DesktopWidgetRect[] {
  if (hits.capture) return [{ x: 0, y: 0, width: viewport.width, height: viewport.height }];
  return [...cardRects, ...hits.rects];
}

export function sameHitRects(left: readonly DesktopWidgetRect[], right: readonly DesktopWidgetRect[]): boolean {
  return (
    left.length === right.length
    && left.every((rect, index) => {
      const other = right[index];
      return rect.x === other.x && rect.y === other.y && rect.width === other.width && rect.height === other.height;
    })
  );
}
