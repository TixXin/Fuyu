import { useEffect, useLayoutEffect, useRef, useState, type FocusEvent, type PointerEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { CARD_EDGE, CARD_OFFSET, cardLeft, cardTop, type HorizontalBounds } from "./hoverCardPlacement";
import { HIDE_TOOLTIP_EVENT } from "./IconButtonTooltip";
import "./IslandHoverCard.css";

export type HoverCardLine = { text: string; color?: string; muted?: boolean; wrap?: boolean; heading?: boolean; value?: string; content?: ReactNode };

const LINGER_MS = 220;

type IslandHoverCardProps = {
  lines: readonly HoverCardLine[];
  children: ReactNode;
  delayMs?: number;
  suppressed?: boolean;
  alignTo?: string;
  portalTo?: string;
  anchorClassName?: string;
  cardClassName?: string;
  onOpen?: () => void;
};

type Place = {
  top: number;
  bottom: number;
  limit: number;
  minTop?: number;
  bounds?: HorizontalBounds;
  center: number;
  root: Element;
};

export function IslandHoverCard({
  lines,
  children,
  delayMs = 200,
  suppressed = false,
  alignTo = ".island",
  portalTo = ".stage",
  anchorClassName,
  cardClassName,
  onOpen,
}: IslandHoverCardProps) {
  const anchorRef = useRef<HTMLSpanElement>(null);
  const cardRef = useRef<HTMLDivElement>(null);
  const timerRef = useRef<number | undefined>(undefined);
  const moveFrameRef = useRef(0);
  const pendingMoveRef = useRef(false);
  const cardWidthRef = useRef<number | null>(null);
  const [place, setPlace] = useState<Place | null>(null);
  const placeRef = useRef<Place | null>(null);
  placeRef.current = place;
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);
  const pointerRef = useRef<number | null>(null);
  const interactive = lines.some((line) => line.content !== undefined);

  const cancelMove = () => {
    if (moveFrameRef.current !== 0) {
      window.cancelAnimationFrame(moveFrameRef.current);
      moveFrameRef.current = 0;
    }
    pendingMoveRef.current = false;
  };

  const syncLeft = (pointerX: number | null) => {
    const currentPlace = placeRef.current;
    const width = cardWidthRef.current;
    if (!currentPlace || width === null) return;
    const next = cardLeft(currentPlace.center, width, window.innerWidth, pointerX, currentPlace.bounds);
    setPos((prev) => (!prev || prev.left === next ? prev : { left: next, top: prev.top }));
  };

  const show = () => {
    const anchor = anchorRef.current;
    if (!anchor) return;
    if (anchor.closest(".island--preview") || anchor.closest(".island--preview-chip-context .island__collapsed")) return;
    cancelMove();
    cardWidthRef.current = null;
    const island = anchor.closest(".island");
    const expanded = island?.classList.contains("island--expanded") === true;
    const aligned = (alignTo === ".island" && expanded ? anchor : anchor.closest(alignTo)) ?? anchor;
    const rect = aligned.getBoundingClientRect();
    const confineToIsland = Boolean(island && (expanded || island !== aligned));
    const islandRect = confineToIsland ? island!.getBoundingClientRect() : null;
    const limit = islandRect ? Math.min(window.innerHeight, islandRect.bottom) - CARD_EDGE : window.innerHeight;
    const minTop = islandRect ? Math.max(0, islandRect.top) + CARD_EDGE : undefined;
    const bounds = islandRect
      ? { left: Math.max(0, islandRect.left), right: Math.min(window.innerWidth, islandRect.right) }
      : undefined;
    onOpen?.();
    setPos(null);
    setPlace({ top: rect.top, bottom: rect.bottom, limit, minTop, bounds, center: rect.left + rect.width / 2, root: anchor.closest(portalTo) ?? document.body });
  };
  const hide = () => {
    window.clearTimeout(timerRef.current);
    cancelMove();
    cardWidthRef.current = null;
    pointerRef.current = null;
    setPlace(null);
  };
  const hideLater = () => {
    window.clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(hide, LINGER_MS);
  };
  const onPointerEnter = (event: PointerEvent) => {
    if (interactive && placeRef.current) {
      window.clearTimeout(timerRef.current);
      return;
    }
    pointerRef.current = event.clientX;
    schedule();
  };
  const onPointerMove = (event: PointerEvent) => {
    pointerRef.current = event.clientX;
    if (interactive || !placeRef.current || cardWidthRef.current === null) return;
    if (moveFrameRef.current === 0) {
      syncLeft(event.clientX);
      moveFrameRef.current = window.requestAnimationFrame(() => {
        moveFrameRef.current = 0;
        if (pendingMoveRef.current) {
          pendingMoveRef.current = false;
          syncLeft(pointerRef.current);
        }
      });
    } else {
      pendingMoveRef.current = true;
    }
  };
  const schedule = () => {
    window.clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(show, delayMs);
  };
  const onFocus = (event: FocusEvent) => {
    if (interactive && placeRef.current) return;
    if (event.target instanceof Element && event.target.matches(":focus-visible")) show();
  };

  useEffect(() => {
    if (!suppressed) return;
    window.clearTimeout(timerRef.current);
    cancelMove();
    cardWidthRef.current = null;
    setPlace(null);
  }, [suppressed]);
  useEffect(() => {
    const onHide = () => {
      window.clearTimeout(timerRef.current);
      cancelMove();
      cardWidthRef.current = null;
      pointerRef.current = null;
      setPlace(null);
    };
    window.addEventListener(HIDE_TOOLTIP_EVENT, onHide);
    return () => {
      window.removeEventListener(HIDE_TOOLTIP_EVENT, onHide);
      window.clearTimeout(timerRef.current);
      cancelMove();
    };
  }, []);

  useLayoutEffect(() => {
    const card = cardRef.current;
    if (!place || !card) return;
    const size = card.getBoundingClientRect();
    cardWidthRef.current = size.width;
    const left = cardLeft(place.center, size.width, window.innerWidth, interactive ? null : pointerRef.current, place.bounds);
    const top = cardTop(place.top, place.bottom, size.height, place.limit, place.minTop);
    setPos((prev) => (prev?.left === left && prev.top === top ? prev : { left, top }));
  }, [place, lines, interactive]);

  const open = place !== null && !suppressed && lines.length > 0;
  return (
    <span
      ref={anchorRef}
      className={anchorClassName ? `island-hover-card__anchor ${anchorClassName}` : "island-hover-card__anchor"}
      onPointerEnter={onPointerEnter}
      onPointerMove={onPointerMove}
      onPointerLeave={interactive ? hideLater : hide}
      onPointerDown={hide}
      onFocus={onFocus}
      onBlur={hide}
    >
      {children}
      {open && createPortal(
        <div
          ref={cardRef}
          className={["island-hover-card", interactive ? "island-hover-card--interactive" : "", cardClassName].filter(Boolean).join(" ")}
          role={interactive ? "group" : "tooltip"}
          onPointerDown={interactive ? (event) => event.stopPropagation() : undefined}
          onClick={interactive ? (event) => event.stopPropagation() : undefined}
          style={{ top: pos?.top ?? place.bottom + CARD_OFFSET, left: pos?.left ?? place.center, visibility: pos === null ? "hidden" : undefined }}
        >
          {lines.map((line, index) => (
            <div key={index} className={`island-hover-card__line${line.muted ? " island-hover-card__line--muted" : ""}${line.wrap ? " island-hover-card__line--wrap" : ""}${line.heading ? " island-hover-card__line--heading" : ""}${line.value ? " island-hover-card__line--row" : ""}`}>
              {line.color && <span className="island-hover-card__dot" style={{ background: line.color }} aria-hidden="true" />}
              {line.content ?? <span>{line.text}</span>}
              {line.value && <strong className="island-hover-card__value">{line.value}</strong>}
            </div>
          ))}
        </div>,
        place.root,
      )}
    </span>
  );
}
