import { useCallback, useMemo } from "react";
import {
  arrangeDesktopRect,
  resolveDesktopLayout,
  type DesktopArrangeResult,
} from "../../features/desktop-widgets/arrange";
import { computeResizedRect } from "../../features/desktop-widgets/layout";
import type { DesktopWidgetRect } from "../../features/desktop-widgets/types";
import type { DragState, ResizeState } from "./useDesktopCardTransform";

export type DesktopArrangeFn = (
  id: string,
  desired: DesktopWidgetRect,
  origin: DesktopWidgetRect,
  snap: boolean,
) => DesktopArrangeResult;

export type DesktopArrangePreview = DesktopArrangeResult & { id: string };

type Viewport = { width: number; height: number };

export function dragOriginRect(drag: DragState): DesktopWidgetRect {
  return { x: drag.originX, y: drag.originY, width: drag.width, height: drag.height };
}

export function dragTargetRect(drag: DragState): DesktopWidgetRect {
  return { x: drag.originX + drag.dx, y: drag.originY + drag.dy, width: drag.width, height: drag.height };
}

export function resizeOriginRect(resize: ResizeState): DesktopWidgetRect {
  return { x: resize.originX, y: resize.originY, width: resize.originWidth, height: resize.originHeight };
}

export function resizeTargetRect(resize: ResizeState, viewport: Viewport): DesktopWidgetRect {
  return computeResizedRect(resizeOriginRect(resize), resize.dir, resize.lastDx, resize.lastDy, viewport, resize.bounds, {
    snap: true,
  });
}

export function useDesktopArrangement(
  entries: readonly { id: string; rect: DesktopWidgetRect; anchored: boolean }[],
  viewport: Viewport,
) {
  const layout = useMemo(() => {
    const ordered = [...entries.filter((entry) => entry.anchored), ...entries.filter((entry) => !entry.anchored)];
    return resolveDesktopLayout(ordered, viewport);
  }, [entries, viewport]);

  const arrange = useCallback<DesktopArrangeFn>(
    (id, desired, origin, snap) => {
      const others: DesktopWidgetRect[] = [];
      for (const [otherId, rect] of layout) {
        if (otherId !== id) others.push(rect);
      }
      return arrangeDesktopRect(desired, others, viewport, { origin, snap });
    },
    [layout, viewport],
  );

  return { layout, arrange };
}

export function useArrangePreview(
  drag: DragState | null,
  resize: ResizeState | null,
  arrange: DesktopArrangeFn,
  viewport: Viewport,
): DesktopArrangePreview | null {
  return useMemo(() => {
    if (drag) return { id: drag.id, ...arrange(drag.id, dragTargetRect(drag), dragOriginRect(drag), true) };
    if (resize) {
      return { id: resize.id, ...arrange(resize.id, resizeTargetRect(resize, viewport), resizeOriginRect(resize), false) };
    }
    return null;
  }, [arrange, drag, resize, viewport]);
}
