import { useCallback, useEffect, useRef, useState } from "react";
import { HIDE_TOOLTIP_EVENT } from "../../components/IconButtonTooltip";
import { listenIslandHover } from "./api";
import {
  ACTION_ZONE_RECHECK_MS,
  advancePointerTrail,
  EMPTY_POINTER_TRAIL,
  hasActionZoneTargets,
  resolveHoverExpandDelay,
  shouldDeferForActionZone,
  type PointerTrail,
} from "./hoverActionZone";
import { PREVIEW_LEAVE_MS } from "./hoverPreview";
import type { IslandMode } from "./types";

type HoverPreviewOptions = {
  enabled: boolean;
  delayMs: number;
  autoExpandMs: number;
  paused: boolean;
  hasContent: boolean;
  chipContext: boolean;
  pauseAutoExpand: boolean;
  mode: IslandMode;
  isTucked: boolean;
  onExpand: () => void;
};

export function useHoverPreview({
  enabled,
  delayMs,
  autoExpandMs,
  paused,
  hasContent,
  chipContext,
  pauseAutoExpand,
  mode,
  isTucked,
  onExpand,
}: HoverPreviewOptions) {
  const [previewOpen, setPreviewOpen] = useState(false);
  const [isHovering, setIsHovering] = useState(false);
  const hoveringRef = useRef(false);
  const armedRef = useRef(true);
  const pointerTrailRef = useRef<PointerTrail>(EMPTY_POINTER_TRAIL);
  const hoverEnteredAtRef = useRef<number | null>(null);
  const openTimerRef = useRef<number | undefined>(undefined);
  const closeTimerRef = useRef<number | undefined>(undefined);
  const autoTimerRef = useRef<number | undefined>(undefined);

  const closePreview = useCallback(() => {
    window.clearTimeout(openTimerRef.current);
    window.clearTimeout(closeTimerRef.current);
    window.clearTimeout(autoTimerRef.current);
    if (hoveringRef.current) armedRef.current = false;
    setPreviewOpen(false);
  }, []);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    void listenIslandHover((inside) => {
      hoveringRef.current = inside;
      if (inside) {
        if (hoverEnteredAtRef.current === null) hoverEnteredAtRef.current = Date.now();
      } else {
        armedRef.current = true;
        pointerTrailRef.current = EMPTY_POINTER_TRAIL;
        hoverEnteredAtRef.current = null;
      }
      setIsHovering(inside);
    }).then((stop) => {
      if (cancelled) stop();
      else unlisten = stop;
    }).catch(() => {});
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target instanceof Element ? event.target : null;
      if (target?.closest(".island-hover-preview")) return;
      window.clearTimeout(openTimerRef.current);
      window.clearTimeout(autoTimerRef.current);
      armedRef.current = false;
      setPreviewOpen(false);
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.altKey) {
        window.clearTimeout(openTimerRef.current);
        armedRef.current = false;
        setPreviewOpen(false);
      }
    };
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, []);

  useEffect(() => {
    if (!enabled || mode !== "collapsed" || isTucked || paused || !hasContent) {
      window.clearTimeout(openTimerRef.current);
      window.clearTimeout(closeTimerRef.current);
      window.clearTimeout(autoTimerRef.current);
      if (paused && hoveringRef.current) armedRef.current = false;
      setPreviewOpen(false);
    }
  }, [enabled, hasContent, isTucked, mode, paused]);

  useEffect(() => {
    if (!enabled || mode !== "collapsed" || isTucked || paused || previewOpen) {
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
  }, [enabled, isTucked, mode, paused, previewOpen]);

  useEffect(() => {
    if (!enabled || !isHovering || mode !== "collapsed" || isTucked || paused || !hasContent || previewOpen || !armedRef.current) {
      return;
    }
    const now = Date.now();
    const enteredAt = hoverEnteredAtRef.current ?? now;
    hoverEnteredAtRef.current = enteredAt;
    const initialDelay = resolveHoverExpandDelay(delayMs, hasActionZoneTargets(document), now - enteredAt);
    const open = () => {
      if (
        shouldDeferForActionZone(document, pointerTrailRef.current, Date.now(), {
          noticeOnly: chipContext,
          hoverEnteredAt: hoverEnteredAtRef.current,
        })
      ) {
        openTimerRef.current = window.setTimeout(open, Math.max(delayMs, ACTION_ZONE_RECHECK_MS));
        return;
      }
      setPreviewOpen(true);
    };
    openTimerRef.current = window.setTimeout(open, initialDelay);
    return () => window.clearTimeout(openTimerRef.current);
  }, [chipContext, delayMs, enabled, hasContent, isHovering, isTucked, mode, paused, previewOpen]);

  useEffect(() => {
    if (previewOpen) {
      window.dispatchEvent(new Event(HIDE_TOOLTIP_EVENT));
    }
  }, [previewOpen]);

  useEffect(() => {
    if (!previewOpen || isHovering) {
      window.clearTimeout(closeTimerRef.current);
      return;
    }
    closeTimerRef.current = window.setTimeout(() => {
      setPreviewOpen(false);
    }, PREVIEW_LEAVE_MS);
    return () => window.clearTimeout(closeTimerRef.current);
  }, [isHovering, previewOpen]);

  useEffect(() => {
    if (!previewOpen || autoExpandMs <= 0 || !isHovering || pauseAutoExpand) {
      window.clearTimeout(autoTimerRef.current);
      return;
    }
    autoTimerRef.current = window.setTimeout(() => {
      armedRef.current = false;
      setPreviewOpen(false);
      onExpand();
    }, autoExpandMs);
    return () => window.clearTimeout(autoTimerRef.current);
  }, [autoExpandMs, isHovering, onExpand, pauseAutoExpand, previewOpen]);

  return {
    previewOpen: enabled && mode === "collapsed" && !isTucked && !paused && hasContent && previewOpen,
    closePreview,
  };
}
