import { useCallback, useRef, useState, type PointerEvent as ReactPointerEvent, type RefObject } from "react";
import { getDesktopWidgetCursorTarget, setDesktopWidgetsInteractive } from "../../features/desktop-widgets/api";
import {
  isPointOutsideViewport,
  stagePointFromClient,
  type DesktopCursorTarget,
} from "../../features/desktop-widgets/dragCoords";
import {
  computeResizedRect,
  updateDesktopWidgetPosition,
  updateDesktopWidgetRect,
  type DesktopResizeBounds,
  type DesktopResizeDirection,
} from "../../features/desktop-widgets/layout";
import type { DesktopWidgetItem, DesktopWidgetRect, DesktopWidgetsSettings } from "../../features/desktop-widgets/types";
import {
  dragOriginRect,
  dragTargetRect,
  resizeOriginRect,
  resizeTargetRect,
  type DesktopArrangeFn,
} from "./useDesktopArrangement";

export type DragState = {
  id: string;
  startStageX: number;
  startStageY: number;
  lastStageX: number;
  lastStageY: number;
  grabOffsetX: number;
  grabOffsetY: number;
  originX: number;
  originY: number;
  width: number;
  height: number;
  dx: number;
  dy: number;
};

export type ResizeBounds = DesktopResizeBounds;

export type ResizeState = {
  id: string;
  dir: DesktopResizeDirection;
  startStageX: number;
  startStageY: number;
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
  arrange,
  stageRef,
  canvasMonitorKey = null,
  canCrossMonitor = false,
  onDropToMonitor,
}: {
  locked: boolean;
  viewport: { width: number; height: number };
  save: (updater: (prev: DesktopWidgetsSettings) => DesktopWidgetsSettings) => DesktopWidgetsSettings;
  onStart: () => void;
  arrange: DesktopArrangeFn;
  stageRef?: RefObject<HTMLElement | null>;
  canvasMonitorKey?: string | null;
  canCrossMonitor?: boolean;
  onDropToMonitor?: (id: string, target: DesktopCursorTarget, grabOffset: { x: number; y: number }) => void;
}) {
  const [drag, setDrag] = useState<DragState | null>(null);
  const [resize, setResize] = useState<ResizeState | null>(null);
  const dragActiveRef = useRef(false);
  const dragRef = useRef<DragState | null>(null);

  const stagePoint = useCallback(
    (event: { clientX: number; clientY: number }) =>
      stagePointFromClient(event.clientX, event.clientY, stageRef?.current?.getBoundingClientRect() ?? null),
    [stageRef],
  );

  const beginDrag = useCallback(
    (item: DesktopWidgetItem, rect: DesktopWidgetRect) => (event: ReactPointerEvent<HTMLElement>) => {
      if (locked || event.button !== 0) return;
      event.preventDefault();
      event.stopPropagation();
      try {
        event.currentTarget.setPointerCapture(event.pointerId);
      } catch {
        undefined;
      }
      onStart();
      const start = stagePoint(event);
      const initial: DragState = {
        id: item.id,
        startStageX: start.x,
        startStageY: start.y,
        lastStageX: start.x,
        lastStageY: start.y,
        grabOffsetX: start.x - rect.x,
        grabOffsetY: start.y - rect.y,
        originX: rect.x,
        originY: rect.y,
        width: rect.width,
        height: rect.height,
        dx: 0,
        dy: 0,
      };
      dragActiveRef.current = true;
      dragRef.current = initial;
      setDrag(initial);
      void setDesktopWidgetsInteractive(true).catch(() => undefined);
    },
    [locked, onStart, stagePoint],
  );

  const moveDrag = useCallback(
    (event: ReactPointerEvent<HTMLElement>) => {
      const current = dragRef.current;
      if (!dragActiveRef.current || !current) return;
      const point = stagePoint(event);
      const next: DragState = {
        ...current,
        lastStageX: point.x,
        lastStageY: point.y,
        dx: point.x - current.startStageX,
        dy: point.y - current.startStageY,
      };
      dragRef.current = next;
      setDrag(next);
    },
    [stagePoint],
  );

  const commitLocalDrop = useCallback(
    (snapshot: DragState) => {
      const result = arrange(snapshot.id, dragTargetRect(snapshot), dragOriginRect(snapshot), true);
      if (result && !result.rejected) {
        save((prev) =>
          updateDesktopWidgetPosition(prev, snapshot.id, result.rect.x, result.rect.y, viewport.width, viewport.height),
        );
      }
    },
    [arrange, save, viewport.height, viewport.width],
  );

  const finishDrag = useCallback(
    (commit: boolean, event?: { clientX: number; clientY: number }) => {
      if (!dragActiveRef.current) return;
      dragActiveRef.current = false;
      const baseSnapshot = dragRef.current;
      dragRef.current = null;
      setDrag(null);
      const snapshot = commit && baseSnapshot && event
        ? (() => {
            const point = stagePoint(event);
            return {
              ...baseSnapshot,
              lastStageX: point.x,
              lastStageY: point.y,
              dx: point.x - baseSnapshot.startStageX,
              dy: point.y - baseSnapshot.startStageY,
            };
          })()
        : baseSnapshot;
      if (commit && snapshot) {
        const crossed =
          canCrossMonitor
          && Boolean(onDropToMonitor)
          && isPointOutsideViewport({ x: snapshot.lastStageX, y: snapshot.lastStageY }, viewport);
        if (crossed && onDropToMonitor) {
          void getDesktopWidgetCursorTarget()
            .then((target) => {
              if (target && target.monitorKey !== canvasMonitorKey) {
                onDropToMonitor(snapshot.id, target, { x: snapshot.grabOffsetX, y: snapshot.grabOffsetY });
              } else {
                commitLocalDrop(snapshot);
              }
            })
            .catch(() => commitLocalDrop(snapshot));
        } else {
          commitLocalDrop(snapshot);
        }
      }
      void setDesktopWidgetsInteractive(false).catch(() => undefined);
    },
    [canCrossMonitor, canvasMonitorKey, commitLocalDrop, onDropToMonitor, stagePoint, viewport],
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
        const start = stagePoint(event);
        setResize({
          id: item.id,
          dir,
          startStageX: start.x,
          startStageY: start.y,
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
    [locked, onStart, stagePoint],
  );

  const moveResize = useCallback(
    (event: ReactPointerEvent<HTMLElement>) => {
      const point = stagePoint(event);
      setResize((current) => {
        if (!current) return null;
        const dx = point.x - current.startStageX;
        const dy = point.y - current.startStageY;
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
    [stagePoint, viewport],
  );

  const finishResize = useCallback(
    (commit: boolean) => {
      setResize((current) => {
        if (!current) return null;
        const result = commit
          ? arrange(current.id, resizeTargetRect(current, viewport), resizeOriginRect(current), false)
          : null;
        if (result && !result.rejected) {
          save((prev) =>
            updateDesktopWidgetRect(prev, current.id, result.rect, viewport.width, viewport.height, current.bounds),
          );
        }
        return null;
      });
      void setDesktopWidgetsInteractive(false).catch(() => undefined);
    },
    [arrange, save, viewport],
  );

  return { drag, resize, beginDrag, moveDrag, finishDrag, beginResize, moveResize, finishResize };
}
