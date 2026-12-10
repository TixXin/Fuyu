import { useEffect, useRef, type PointerEvent } from "react";
import { autoMosaicAt } from "../../features/screenshot/annotations";
import { screenshotOverlayPointerLeft } from "../../features/screenshot/api";
import { hitTest, pixelAt, toPixels, type PixelRect, type Point, type Size } from "../../features/screenshot/selection";
import type { AnnotationSelect } from "./useAnnotationSelect";
import type { Annotations } from "./useAnnotations";
import type { useMeasure } from "./useMeasure";
import { capturePointer, GRAB, type PointerCoords, type useSelection } from "./useSelection";

type Selection = ReturnType<typeof useSelection>;

type OverlayPointer = {
  scale: number;
  bounds: Size | null;
  chosen: PixelRect | null;
  leaving: boolean;
  measure: ReturnType<typeof useMeasure>;
  annotations: Annotations;
  select: AnnotationSelect;
  selection: Pick<Selection, "dragging" | "onPointerDown" | "onPointerMove" | "onPointerUp" | "onPointerLeave">;
};

export function useOverlayPointer({ scale, bounds, chosen, leaving, measure, annotations, select, selection }: OverlayPointer) {
  const { dragging, onPointerDown, onPointerMove, onPointerUp, onPointerLeave } = selection;
  const at = (event: PointerCoords) => toPixels({ x: event.clientX, y: event.clientY }, scale);
  const grabbedAt = (point: Point) => (chosen ? hitTest(chosen, point, GRAB * scale) : null);
  const moveFrameRef = useRef(0);
  const pendingMoveRef = useRef<PointerCoords | null>(null);
  const latestMoveRef = useRef<(coords: PointerCoords) => void>(() => {});
  const shiftRef = useRef(false);
  latestMoveRef.current = (coords: PointerCoords) => {
    onPointerMove(coords);
    const point = toPixels({ x: coords.clientX, y: coords.clientY }, scale);
    annotations.extend(point, shiftRef.current);
    select.move(point);
  };

  const flushMove = () => {
    if (moveFrameRef.current !== 0) {
      window.cancelAnimationFrame(moveFrameRef.current);
      moveFrameRef.current = 0;
    }
    const coords = pendingMoveRef.current;
    if (coords) {
      pendingMoveRef.current = null;
      latestMoveRef.current(coords);
    }
  };

  useEffect(() => () => {
    if (moveFrameRef.current !== 0) window.cancelAnimationFrame(moveFrameRef.current);
  }, []);

  const handlePointerDown = (event: PointerEvent<HTMLElement>) => {
    if (leaving) return;
    flushMove();
    if (measure.active && event.button === 0 && bounds) {
      capturePointer(event);
      measure.begin(pixelAt(at(event), bounds));
      return;
    }
    if (!annotations.tool && chosen && event.button === 0) {
      const spot = autoMosaicAt(annotations.items, at(event));
      if (spot) {
        annotations.remove(spot);
        return;
      }
      if (select.pick(at(event), grabbedAt(at(event)) === "inside")) {
        capturePointer(event);
        return;
      }
    }
    if (annotations.tool && chosen && event.button === 0) {
      const point = at(event);
      const grab = grabbedAt(point);
      if (grab === "inside") {
        capturePointer(event);
        annotations.begin(point);
        return;
      }
      if (grab === null) return;
    }
    onPointerDown(event);
  };

  const handlePointerMove = (event: PointerEvent<HTMLElement>) => {
    if (leaving) return;
    const coords = { clientX: event.clientX, clientY: event.clientY, shiftKey: event.shiftKey };
    shiftRef.current = event.shiftKey;
    if (!dragging && !annotations.drafting && !select.dragging) {
      latestMoveRef.current(coords);
      return;
    }
    pendingMoveRef.current = coords;
    if (moveFrameRef.current === 0) {
      moveFrameRef.current = window.requestAnimationFrame(() => {
        moveFrameRef.current = 0;
        const next = pendingMoveRef.current;
        if (next) {
          pendingMoveRef.current = null;
          latestMoveRef.current(next);
        }
      });
    }
  };

  const handlePointerUp = () => {
    flushMove();
    if (measure.dragging) {
      measure.end();
      return;
    }
    if (!select.end() && !annotations.finish()) onPointerUp();
  };

  const handlePointerLeave = () => {
    flushMove();
    onPointerLeave();
    if (leaving || chosen || dragging || measure.dragging) return;
    screenshotOverlayPointerLeft().catch(() => {});
  };

  return { at, handlePointerDown, handlePointerMove, handlePointerUp, handlePointerLeave };
}
