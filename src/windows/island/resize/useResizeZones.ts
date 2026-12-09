import { isTauri } from "@tauri-apps/api/core";
import { useEffect, useState, type RefObject } from "react";
import { listenIslandHover } from "../api";
import { getResizeState } from "./session.ts";
import { zoneAt, type ResizeEdge } from "./zones.ts";

export type { ResizeEdge } from "./zones.ts";

const ARM_MS = 180;
const NONE: string[] = [];

export function useResizeZones(rootRef: RefObject<HTMLDivElement | null>, expanded: boolean, active: boolean) {
  const [armed, setArmed] = useState<ResizeEdge | null>(null);
  const [near, setNear] = useState<string[]>(NONE);

  useEffect(() => {
    const host = rootRef.current;
    if (!host || !active) return;
    let timer = 0;
    let pending: ResizeEdge | null = null;
    let cancelled = false;
    let unlistenHover: (() => void) | undefined;
    const show = (next: string[]) => setNear((current) => (current.join() === next.join() ? current : next.length ? next : NONE));
    const move = (event: PointerEvent) => {
      if (getResizeState().drag) return;
      const rect = host.getBoundingClientRect();
      if (event.clientX < rect.left || event.clientX > rect.right || event.clientY < rect.top || event.clientY > rect.bottom) {
        leave();
        return;
      }
      const flipped = document.documentElement.dataset.islandEdge === "bottom";
      const zone = zoneAt(event.clientX - rect.left, event.clientY - rect.top, rect.width, rect.height, expanded, flipped);
      show(zone.near);
      if (zone.edge === pending) return;
      pending = zone.edge;
      window.clearTimeout(timer);
      setArmed(null);
      if (zone.edge) timer = window.setTimeout(() => setArmed(zone.edge), ARM_MS);
    };
    const leave = () => {
      if (getResizeState().drag) return;
      window.clearTimeout(timer);
      pending = null;
      show(NONE);
      setArmed(null);
    };
    if (isTauri()) {
      void listenIslandHover((inside) => {
        if (!cancelled && !inside) leave();
      })
        .then((stop) => {
          if (cancelled) stop();
          else unlistenHover = stop;
        })
        .catch(() => undefined);
    }
    window.addEventListener("pointermove", move, true);
    window.addEventListener("blur", leave);
    document.documentElement.addEventListener("pointerleave", leave);
    return () => {
      cancelled = true;
      unlistenHover?.();
      window.clearTimeout(timer);
      window.removeEventListener("pointermove", move, true);
      window.removeEventListener("blur", leave);
      document.documentElement.removeEventListener("pointerleave", leave);
      show(NONE);
      setArmed(null);
    };
  }, [active, expanded, rootRef]);

  return { armed, near };
}
