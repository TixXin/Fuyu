import { useCallback, useState, type PointerEvent as ReactPointerEvent } from "react";
import { setDesktopWidgetsInteractive } from "../../features/desktop-widgets/api";
import {
  clampDesktopWidgetPosition,
  updateDesktopWidgetDimensions,
  updateDesktopWidgetPosition,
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

export type ResizeBounds = { minWidth?: number; minHeight?: number; maxWidth?: number; maxHeight?: number };

export type ResizeState = {
  id: string;
  startClientX: number;
  startClientY: number;
  originWidth: number;
  originHeight: number;
  width: number;
  height: number;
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
    setDrag((current) =>
      current ? { ...current, dx: event.clientX - current.startClientX, dy: event.clientY - current.startClientY } : null,
    );
  }, []);

  const finishDrag = useCallback(
    (commit: boolean) => {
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
    (item: DesktopWidgetItem, width: number, height: number, bounds?: ResizeBounds) =>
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
          startClientX: event.clientX,
          startClientY: event.clientY,
          originWidth: width,
          originHeight: height,
          width,
          height,
          bounds,
        });
        void setDesktopWidgetsInteractive(true).catch(() => undefined);
      },
    [locked, onStart],
  );

  const moveResize = useCallback((event: ReactPointerEvent<HTMLElement>) => {
    setResize((current) => {
      if (!current) return null;
      return {
        ...current,
        width: Math.max(128, current.originWidth + (event.clientX - current.startClientX)),
        height: Math.max(96, current.originHeight + (event.clientY - current.startClientY)),
      };
    });
  }, []);

  const finishResize = useCallback(
    (commit: boolean) => {
      setResize((current) => {
        if (!current) return null;
        if (commit) {
          save((prev) =>
            updateDesktopWidgetDimensions(
              prev,
              current.id,
              current.width,
              current.height,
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
    [save, viewport.height, viewport.width],
  );

  return { drag, resize, beginDrag, moveDrag, finishDrag, beginResize, moveResize, finishResize };
}
