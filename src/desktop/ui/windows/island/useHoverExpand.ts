import { useEffect, useRef, useState } from "react";
import { isIslandHeld, msSinceIslandRelease } from "./islandHold";
import { listenIslandHover } from "./api";
import { forgetHoverOpen, noteHoverOpen } from "./hoverOpenClick.ts";
import {
  ACTION_ZONE_RECHECK_MS,
  advancePointerTrail,
  EMPTY_POINTER_TRAIL,
  hasActionZoneTargets,
  resolveHoverExpandDelay,
  shouldDeferForActionZone,
  type PointerTrail,
} from "./hoverActionZone";
import type { IslandMode } from "./types";

const RELEASE_GRACE_MS = 1000;

type HoverExpandOptions = {
  expandOnHover: boolean;
  collapseOnLeave: boolean;
  openedByHover?: boolean;
  delayMs: number;
  paused: boolean;
  bannerHovered?: boolean;
  collapseDelayMs: number;
  mode: IslandMode;
  isTucked: boolean;
  onExpand: () => void;
  onCollapse: () => void;
};

export function isEditingText() {
  const element = document.activeElement;
  return (
    element instanceof HTMLTextAreaElement ||
    (element instanceof HTMLInputElement && !["button", "checkbox", "radio", "range", "submit"].includes(element.type)) ||
    (element instanceof HTMLElement && element.isContentEditable)
  );
}

export function hasTextSelection() {
  const selection = window.getSelection();
  return Boolean(selection && !selection.isCollapsed && selection.toString().length > 0);
}

export function useHoverExpand({ expandOnHover, collapseOnLeave, openedByHover = false, delayMs, paused, bannerHovered = false, collapseDelayMs, mode, isTucked, onExpand, onCollapse }: HoverExpandOptions) {
  const [isHovering, setIsHovering] = useState(false);
  const isHoveringRef = useRef(false);
  const modeRef = useRef(mode);
  const armedRef = useRef(true);
  const enteredRef = useRef(false);
  const pressingRef = useRef(false);
  const bannerHoveredRef = useRef(bannerHovered);
  bannerHoveredRef.current = bannerHovered;
  const pointerTrailRef = useRef<PointerTrail>(EMPTY_POINTER_TRAIL);
  const hoverEnteredAtRef = useRef<number | null>(null);
  const expandTimerRef = useRef<number | undefined>(undefined);

  useEffect(() => {
    let didCancel = false;
    let unlisten: (() => void) | null = null;

    void listenIslandHover((inside) => {
      isHoveringRef.current = inside;
      if (inside) {
        if (modeRef.current === "expanded") enteredRef.current = true;
        else if (hoverEnteredAtRef.current === null) hoverEnteredAtRef.current = Date.now();
      } else {
        armedRef.current = true;
        pointerTrailRef.current = EMPTY_POINTER_TRAIL;
        hoverEnteredAtRef.current = null;
      }
      setIsHovering(inside);
    })
      .then((nextUnlisten) => {
        if (didCancel) nextUnlisten();
        else unlisten = nextUnlisten;
      })
      .catch((error) => {
        console.error("Failed to listen for island hover", error);
      });

    return () => {
      didCancel = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    const press = () => {
      window.clearTimeout(expandTimerRef.current);
      armedRef.current = false;
      pressingRef.current = true;
    };
    const release = () => {
      pressingRef.current = false;
    };

    window.addEventListener("pointerdown", press, true);
    window.addEventListener("pointerup", release, true);
    window.addEventListener("pointercancel", release, true);
    window.addEventListener("blur", release);
    return () => {
      window.removeEventListener("pointerdown", press, true);
      window.removeEventListener("pointerup", release, true);
      window.removeEventListener("pointercancel", release, true);
      window.removeEventListener("blur", release);
    };
  }, []);

  useEffect(() => {
    modeRef.current = mode;
    if (mode === "collapsed") {
      enteredRef.current = false;
      forgetHoverOpen();
      if (isHoveringRef.current) armedRef.current = false;
    } else if (isHoveringRef.current || openedByHover) {
      enteredRef.current = true;
    }
  }, [mode, openedByHover]);

  const wasTuckedRef = useRef(isTucked);
  useEffect(() => {
    if (wasTuckedRef.current && !isTucked && (isHoveringRef.current || document.querySelector(".island:hover"))) {
      armedRef.current = false;
    }
    wasTuckedRef.current = isTucked;
  }, [isTucked]);

  useEffect(() => {
    if (!expandOnHover || mode !== "collapsed" || isTucked) {
      pointerTrailRef.current = EMPTY_POINTER_TRAIL;
      hoverEnteredAtRef.current = null;
      return;
    }
    const onPointer = (event: PointerEvent) => {
      pointerTrailRef.current = advancePointerTrail(pointerTrailRef.current, {
        x: event.clientX,
        y: event.clientY,
        at: Date.now(),
      });
    };
    window.addEventListener("pointermove", onPointer, { passive: true, capture: true });
    window.addEventListener("pointerover", onPointer, { passive: true, capture: true });
    return () => {
      window.removeEventListener("pointermove", onPointer, true);
      window.removeEventListener("pointerover", onPointer, true);
    };
  }, [expandOnHover, isTucked, mode]);

  useEffect(() => {
    if (!expandOnHover || !isHovering || mode !== "collapsed" || isTucked || !armedRef.current) {
      return;
    }
    if (paused) {
      armedRef.current = false;
      return;
    }

    const now = Date.now();
    const enteredAt = hoverEnteredAtRef.current ?? now;
    hoverEnteredAtRef.current = enteredAt;
    const initialDelay = resolveHoverExpandDelay(delayMs, hasActionZoneTargets(document), now - enteredAt);

    const open = () => {
      if (
        bannerHoveredRef.current
        || shouldDeferForActionZone(document, pointerTrailRef.current, Date.now(), {
          hoverEnteredAt: hoverEnteredAtRef.current,
        })
      ) {
        expandTimerRef.current = window.setTimeout(open, Math.max(delayMs, ACTION_ZONE_RECHECK_MS));
        return;
      }
      armedRef.current = false;
      enteredRef.current = true;
      noteHoverOpen();
      onExpand();
    };

    expandTimerRef.current = window.setTimeout(open, initialDelay);
    return () => window.clearTimeout(expandTimerRef.current);
  }, [delayMs, expandOnHover, isHovering, isTucked, mode, onExpand, paused]);

  useEffect(() => {
    if (!collapseOnLeave || isHovering || isTucked || mode !== "expanded" || !enteredRef.current) {
      return;
    }

    let timer: number | undefined;
    const close = () => {
      if (pressingRef.current || isEditingText() || hasTextSelection() || isIslandHeld()) {
        timer = window.setTimeout(close, Math.max(collapseDelayMs, 200));
        return;
      }
      const grace = Math.max(RELEASE_GRACE_MS, collapseDelayMs) - msSinceIslandRelease();
      if (grace > 0) {
        timer = window.setTimeout(close, grace);
        return;
      }
      onCollapse();
    };

    timer = window.setTimeout(close, collapseDelayMs);
    return () => window.clearTimeout(timer);
  }, [collapseDelayMs, collapseOnLeave, isHovering, isTucked, mode, onCollapse]);
}
