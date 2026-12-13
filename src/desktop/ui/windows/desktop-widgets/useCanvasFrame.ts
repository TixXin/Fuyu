import { useEffect, useMemo, useRef, useState, type Dispatch, type RefObject, type SetStateAction } from "react";
import { isMacOS } from "../../lib/platform";
import {
  getDesktopWidgetFrame,
  listenDesktopWidgetsFrame,
  setDesktopWidgetFrame,
} from "../../features/desktop-widgets/api";
import { resolveResizeStageOffset } from "../../features/desktop-widgets/dragCoords";
import {
  CANVAS_SHRINK_DELAY_MS,
  parseCanvasFrameState,
  planCanvasFrame,
  sameCanvasFrame,
  type CanvasFrame,
  type CanvasFrameState,
} from "../../features/desktop-widgets/frame";
import type { DesktopWidgetRect } from "../../features/desktop-widgets/types";

function initialState(): CanvasFrameState {
  const width = window.innerWidth || 1280;
  const height = window.innerHeight || 800;
  return { x: 0, y: 0, width, height, workWidth: width, workHeight: height };
}

function sameState(a: CanvasFrameState, b: CanvasFrameState): boolean {
  return (
    sameCanvasFrame(a, b)
    && a.workWidth === b.workWidth
    && a.workHeight === b.workHeight
    && a.workX === b.workX
    && a.workY === b.workY
  );
}

export function useStageOriginSync(
  stageRef: RefObject<HTMLElement | null>,
  pendingFrameRef: RefObject<CanvasFrame | null>,
) {
  useEffect(() => {
    if (isMacOS) return undefined;
    const onResize = () => {
      const stage = stageRef.current;
      const offset = resolveResizeStageOffset(pendingFrameRef.current, window.innerWidth, window.innerHeight);
      if (!stage || !offset) return;
      stage.style.left = `${offset.left}px`;
      stage.style.top = `${offset.top}px`;
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, [pendingFrameRef, stageRef]);
}

export function useCanvasFrameState() {
  const [state, setState] = useState(initialState);

  useEffect(() => {
    let alive = true;
    let stop: (() => void) | null = null;
    const apply = (value: unknown) => {
      const next = parseCanvasFrameState(value);
      if (alive && next) setState((prev) => (sameState(prev, next) ? prev : next));
    };
    void listenDesktopWidgetsFrame(apply)
      .then((unlisten) => {
        if (alive) stop = unlisten;
        else unlisten();
      })
      .catch(() => undefined);
    void getDesktopWidgetFrame().then(apply).catch(() => undefined);
    return () => {
      alive = false;
      stop?.();
    };
  }, []);

  const viewport = useMemo(
    () => ({ width: state.workWidth, height: state.workHeight }),
    [state.workWidth, state.workHeight],
  );
  return { state, setState, viewport };
}

export function useCanvasFramePlanner({
  state,
  setState,
  rects,
  expanded,
  pendingFrameRef,
}: {
  state: CanvasFrameState;
  setState: Dispatch<SetStateAction<CanvasFrameState>>;
  rects: readonly DesktopWidgetRect[];
  expanded: boolean;
  pendingFrameRef?: { current: CanvasFrame | null };
}) {
  const requestId = useRef(0);
  const rectsKey = rects.map((rect) => `${rect.x},${rect.y},${rect.width},${rect.height}`).join(";");
  useEffect(() => {
    const work = { width: state.workWidth, height: state.workHeight };
    const plan = planCanvasFrame(state, work, rects, expanded);
    let timer = 0;
    const request = (frame: CanvasFrame) => {
      const id = ++requestId.current;
      if (pendingFrameRef) pendingFrameRef.current = frame;
      void setDesktopWidgetFrame(frame)
        .then((value) => {
          if (pendingFrameRef && id === requestId.current) pendingFrameRef.current = null;
          const next = parseCanvasFrameState(value);
          if (next && id === requestId.current) setState((prev) => (sameState(prev, next) ? prev : next));
        })
        .catch(() => {
          if (pendingFrameRef && id === requestId.current) pendingFrameRef.current = null;
        });
    };
    if (plan.now) request(plan.now);
    else if (plan.later) {
      const later = plan.later;
      timer = window.setTimeout(() => request(later), CANVAS_SHRINK_DELAY_MS);
    }
    return () => window.clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [rectsKey, expanded, state]);
}
