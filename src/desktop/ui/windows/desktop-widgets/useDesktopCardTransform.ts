import { useCallback, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { setDesktopWidgetsInteractive } from "../../features/desktop-widgets/api";
import {
  clampDesktopWidgetPosition,
  computeResizedRect,
  updateDesktopWidgetPosition,
  updateDesktopWidgetRect,
  type DesktopResizeBounds,
  type DesktopResizeDirection,
} from "../../features/desktop-widgets/layout";
import type { DesktopWidgetItem, DesktopWidgetsSettings } from "../../features/desktop-widgets/types";

export type DragState = {
  id: string;
  startClientX: number;
  startClientY: number;
  originX: number;
  originY: number;
  dx: number;
  dy: number;
};

export type ResizeBounds = DesktopResizeBounds;

export type ResizeState = {
  id: string;
  dir: DesktopResizeDirection;
  startClientX: number;
  startClientY: number;
  originX: number;
  originY: number;
  originWidth: number;
  originHeight: number;
  x: number;
  y: number;
  width: number;
  height: number;
  lastDx: number;
  lastDy: number;
  bounds?: ResizeBounds;
};

export function useDesktopCardTransform({
  locked,
  viewport,
  save,
  onStart,
}: {
  locked: boolean;
  viewport: { width: number; height: number };
  save: (updater: (prev: DesktopWidgetsSettings) => DesktopWidgetsSettings) => DesktopWidgetsSettings;
  onStart: () => void;
}) {
  const [drag, setDrag] = useState<DragState | null>(null);
  const [resize, setResize] = useState<ResizeState | null>(null);
  const dragActiveRef = useRef(false);

  const beginDrag = useCallback(
    (item: DesktopWidgetItem) => (event: ReactPointerEvent<HTMLElement>) => {
      if (locked || event.button !== 0) return;
      event.preventDefault();
      event.stopPropagation();
      try {
        event.currentTarget.setPointerCapture(event.pointerId);
      } catch {
        undefined;
      }
      const clamped = clampDesktopWidgetPosition(item.x, item.y, item.size, viewport.width, viewport.height, item);
      onStart();
      dragActiveRef.current = true;
      setDrag({
        id: item.id,
        startClientX: event.clientX,
        startClientY: event.clientY,
        originX: clamped.x,
        originY: clamped.y,
        dx: 0,
        dy: 0,
      });
      void setDesktopWidgetsInteractive(true).catch(() => undefined);
    },
    [locked, onStart, viewport.height, viewport.width],
  );

  const moveDrag = useCallback((event: ReactPointerEvent<HTMLElement>) => {
    if (!dragActiveRef.current) return;
    setDrag((current) =>
      current ? { ...current, dx: event.clientX - current.startClientX, dy: event.clientY - current.startClientY } : null,
    );
  }, []);

  const finishDrag = useCallback(
    (commit: boolean) => {
      if (!dragActiveRef.current) return;
      dragActiveRef.current = false;
      setDrag((current) => {
        if (!current) return null;
        if (commit) {
          save((prev) =>
            updateDesktopWidgetPosition(
              prev,
              current.id,
              current.originX + current.dx,
              current.originY + current.dy,
              viewport.width,
              viewport.height,
            ),
          );
        }
        return null;
      });
      void setDesktopWidgetsInteractive(false).catch(() => undefined);
    },
    [save, viewport.height, viewport.width],
  );

  const beginResize = useCallback(
    (item: DesktopWidgetItem, x: number, y: number, width: number, height: number, bounds?: ResizeBounds) =>
      (dir: DesktopResizeDirection) =>
      (event: ReactPointerEvent<HTMLElement>) => {
        if (locked || event.button !== 0) return;
        event.preventDefault();
        event.stopPropagation();
        try {
          event.currentTarget.setPointerCapture(event.pointerId);
        } catch {
          undefined;
        }
        onStart();
        setResize({
          id: item.id,
          dir,
          startClientX: event.clientX,
          startClientY: event.clientY,
          originX: x,
          originY: y,
          originWidth: width,
          originHeight: height,
          x,
          y,
          width,
          height,
          lastDx: 0,
          lastDy: 0,
          bounds,
        });
        void setDesktopWidgetsInteractive(true).catch(() => undefined);
      },
    [locked, onStart],
  );

  const moveResize = useCallback(
    (event: ReactPointerEvent<HTMLElement>) => {
      setResize((current) => {
        if (!current) return null;
        const dx = event.clientX - current.startClientX;
        const dy = event.clientY - current.startClientY;
        const next = computeResizedRect(
          {
            x: current.originX,
            y: current.originY,
            width: current.originWidth,
            height: current.originHeight,
          },
          current.dir,
          dx,
          dy,
          viewport,
          current.bounds,
          { snap: false },
        );
        return { ...current, ...next, lastDx: dx, lastDy: dy };
      });
    },
    [viewport],
  );

  const finishResize = useCallback(
    (commit: boolean) => {
      setResize((current) => {
        if (!current) return null;
        if (commit) {
          const snapped = computeResizedRect(
            {
              x: current.originX,
              y: current.originY,
              width: current.originWidth,
              height: current.originHeight,
            },
            current.dir,
            current.lastDx,
            current.lastDy,
            viewport,
            current.bounds,
            { snap: true },
          );
          save((prev) =>
            updateDesktopWidgetRect(
              prev,
              current.id,
              snapped,
              viewport.width,
              viewport.height,
              current.bounds,
            ),
          );
        }
        return null;
      });
      void setDesktopWidgetsInteractive(false).catch(() => undefined);
    },
    [save, viewport],
  );

  return { drag, resize, beginDrag, moveDrag, finishDrag, beginResize, moveResize, finishResize };
}
