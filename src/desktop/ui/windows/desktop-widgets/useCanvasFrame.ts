import { useEffect, useMemo, useRef, useState, type Dispatch, type RefObject, type SetStateAction } from "react";
import { isMacOS } from "../../lib/platform";
import {
  getDesktopWidgetFrame,
  listenDesktopWidgetsFrame,
  setDesktopWidgetFrame,
} from "../../features/desktop-widgets/api";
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

export function useStageOriginSync(stageRef: RefObject<HTMLElement | null>, state: CanvasFrameState) {
  const latest = useRef(state);
  useEffect(() => {
    latest.current = state;
  }, [state]);
  useEffect(() => {
    if (isMacOS) return undefined;
    const onResize = () => {
      const stage = stageRef.current;
      const { workX, workY } = latest.current;
      if (!stage || workX === undefined || workY === undefined) return;
      stage.style.left = `${workX - window.screenX}px`;
      stage.style.top = `${workY - window.screenY}px`;
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, [stageRef]);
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
}: {
  state: CanvasFrameState;
  setState: Dispatch<SetStateAction<CanvasFrameState>>;
  rects: readonly DesktopWidgetRect[];
  expanded: boolean;
}) {
  const requestId = useRef(0);
  const rectsKey = rects.map((rect) => `${rect.x},${rect.y},${rect.width},${rect.height}`).join(";");
  useEffect(() => {
    const work = { width: state.workWidth, height: state.workHeight };
    const plan = planCanvasFrame(state, work, rects, expanded);
    let timer = 0;
    const request = (frame: CanvasFrame) => {
      const id = ++requestId.current;
      void setDesktopWidgetFrame(frame)
        .then((value) => {
          const next = parseCanvasFrameState(value);
          if (next && id === requestId.current) setState((prev) => (sameState(prev, next) ? prev : next));
        })
        .catch(() => undefined);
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
