import { isTauri } from "@tauri-apps/api/core";
import { useEffect, useLayoutEffect, useRef, type RefObject } from "react";
import { listenIslandHover } from "../api";
import { endResizeDrag, getResizeState, subscribeResizeState } from "./session.ts";
import { cursorForHandle, type ResizeCursor } from "./zones.ts";

export type ResizeHandle = { start: () => void; reset?: () => void };
export type HandleCaptureOptions = { expanded: boolean; syncKey: string };

const CURSOR_ATTRIBUTE = "islandResizeCursor";
const REACH = 6;

function handleAt(root: HTMLElement, x: number, y: number) {
  for (const element of root.querySelectorAll<HTMLElement>("[data-resize-handle]")) {
    const style = getComputedStyle(element);
    if (style.pointerEvents === "none" || style.visibility === "hidden") continue;
    const rect = element.getBoundingClientRect();
    if (x >= rect.left - REACH && x <= rect.right + REACH && y >= rect.top - REACH && y <= rect.bottom + REACH) return element;
  }
  return null;
}

function showCursor(cursor: ResizeCursor | null) {
  const root = document.documentElement;
  const previous = root.dataset[CURSOR_ATTRIBUTE] ?? null;
  if (previous === cursor) return;
  if (cursor) root.dataset[CURSOR_ATTRIBUTE] = cursor;
  else delete root.dataset[CURSOR_ATTRIBUTE];
}

export function useHandleCapture(
  rootRef: RefObject<HTMLDivElement | null>,
  handles: Map<string, ResizeHandle>,
  active: boolean,
  options?: HandleCaptureOptions,
) {
  const expanded = options?.expanded ?? true;
  const syncKey = options?.syncKey ?? "";
  const latest = useRef(handles);
  const syncRef = useRef<(() => void) | null>(null);
  useLayoutEffect(() => {
    latest.current = handles;
  });

  useEffect(() => {
    if (!active) {
      showCursor(null);
      return;
    }
    let swallowClick = false;
    let dragCursor: ResizeCursor | null = null;
    let lastPointer: { x: number; y: number } | null = null;
    let cancelled = false;
    let unlistenHover: (() => void) | undefined;

    const findAt = (x: number, y: number) => {
      const root = rootRef.current;
      const element = root && handleAt(root, x, y);
      const name = element?.dataset.resizeHandle ?? "";
      const handle = name ? latest.current.get(name) : undefined;
      return element && handle ? { handle, name } : null;
    };
    const cursorOf = (name: string) => cursorForHandle(name, document.documentElement.dataset.islandEdge === "bottom");
    const sync = () => {
      if (getResizeState().drag) {
        showCursor(dragCursor);
        return;
      }
      dragCursor = null;
      const hit = lastPointer ? findAt(lastPointer.x, lastPointer.y) : null;
      showCursor(hit ? cursorOf(hit.name) : null);
    };
    syncRef.current = sync;
    const clear = () => {
      lastPointer = null;
      if (getResizeState().drag) return;
      dragCursor = null;
      showCursor(null);
    };
    const move = (event: PointerEvent) => {
      if (event.isTrusted && (event.buttons & 1) === 0 && getResizeState().drag) {
        dragCursor = null;
        endResizeDrag();
      }
      lastPointer = { x: event.clientX, y: event.clientY };
      sync();
    };
    const down = (event: PointerEvent) => {
      swallowClick = false;
      if (event.button !== 0) return;
      lastPointer = { x: event.clientX, y: event.clientY };
      const hit = findAt(event.clientX, event.clientY);
      if (!hit) return;
      event.preventDefault();
      event.stopPropagation();
      swallowClick = true;
      dragCursor = cursorOf(hit.name);
      showCursor(dragCursor);
      hit.handle.start();
    };
    const click = (event: MouseEvent) => {
      if (!swallowClick || event.detail === 0) return;
      swallowClick = false;
      event.preventDefault();
      event.stopPropagation();
    };
    const doubleClick = (event: MouseEvent) => {
      const hit = findAt(event.clientX, event.clientY);
      if (!hit?.handle.reset) return;
      event.preventDefault();
      event.stopPropagation();
      hit.handle.reset();
    };
    const up = (event: PointerEvent) => {
      dragCursor = null;
      lastPointer = event.type === "pointercancel" ? null : { x: event.clientX, y: event.clientY };
      if (getResizeState().drag) {
        showCursor(null);
        return;
      }
      sync();
    };
    const onVisibility = () => {
      if (document.hidden) clear();
    };
    const unsubscribe = subscribeResizeState(() => {
      if (!getResizeState().drag) {
        dragCursor = null;
        sync();
      }
    });
    if (isTauri()) {
      void listenIslandHover((inside) => {
        if (!cancelled && !inside) clear();
      })
        .then((stop) => {
          if (cancelled) stop();
          else unlistenHover = stop;
        })
        .catch(() => undefined);
    }
    window.addEventListener("pointermove", move, true);
    window.addEventListener("pointerdown", down, true);
    window.addEventListener("pointerup", up, true);
    window.addEventListener("pointercancel", up, true);
    window.addEventListener("click", click, true);
    window.addEventListener("dblclick", doubleClick, true);
    window.addEventListener("blur", clear);
    document.documentElement.addEventListener("pointerleave", clear);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      cancelled = true;
      syncRef.current = null;
      unsubscribe();
      unlistenHover?.();
      window.removeEventListener("pointermove", move, true);
      window.removeEventListener("pointerdown", down, true);
      window.removeEventListener("pointerup", up, true);
      window.removeEventListener("pointercancel", up, true);
      window.removeEventListener("click", click, true);
      window.removeEventListener("dblclick", doubleClick, true);
      window.removeEventListener("blur", clear);
      document.documentElement.removeEventListener("pointerleave", clear);
      document.removeEventListener("visibilitychange", onVisibility);
      showCursor(null);
    };
  }, [active, expanded, rootRef]);

  useLayoutEffect(() => {
    if (active) syncRef.current?.();
  }, [active, expanded, syncKey]);
}
