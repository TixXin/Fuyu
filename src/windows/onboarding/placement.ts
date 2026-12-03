import type { IslandSpot, SafeInsets } from "./api";
import type { CardLayoutMode } from "./flow.ts";

export type Viewport = { width: number; height: number };

export type CardPlacement = { left: number; width: number; top: number; maxHeight: number; centered: boolean };

const WIDTH_BY_LAYOUT: Record<CardLayoutMode, number> = {
  compact: 480,
  wide: 660,
  stage: 760,
};
const MARGIN = 16;
const GAP = 24;
const CLOSED_TOP_RATIO = 0.11;
const CLOSED_TOP_MAX = 108;
const BOTTOM_RESERVE = 40;
const ROOM_BELOW = 320;
const WORKSPACE_TOP_RATIO = 0.11;
const WORKSPACE_TOP_MAX = 104;
const MIN_HEIGHT = 240;
const SIDE_MIN_WIDTH = WIDTH_BY_LAYOUT.compact;
const NARROW_MIN_WIDTH = 340;
const NO_INSETS: SafeInsets = { top: 0, bottom: 0, left: 0, right: 0 };

function clampedHeight(viewport: Viewport, top: number, bottomMargin: number): number {
  return Math.max(MIN_HEIGHT, viewport.height - top - bottomMargin);
}

function onScreen(placement: CardPlacement, viewport: Viewport, insets: SafeInsets): CardPlacement {
  const minX = Math.max(0, insets.left) + MARGIN;
  const maxRight = Math.max(minX, viewport.width - Math.max(0, insets.right) - MARGIN);
  const width = Math.min(placement.width, maxRight - minX);
  const left = Math.round(Math.min(Math.max(placement.left, minX), maxRight - width));
  const minTop = Math.max(0, insets.top) + MARGIN;
  const bottom = Math.max(minTop, viewport.height - Math.max(0, insets.bottom) - MARGIN);
  const top = Math.max(minTop, Math.min(placement.top, bottom - Math.min(MIN_HEIGHT, bottom - minTop)));
  return { ...placement, left, width, top, maxHeight: Math.min(placement.maxHeight, bottom - top) };
}

export function cardPlacement(
  island: IslandSpot | null,
  viewport: Viewport,
  layout: CardLayoutMode = "stage",
  workspace = false,
  insets: SafeInsets = NO_INSETS,
): CardPlacement {
  return onScreen(placeCard(island, viewport, layout, workspace, insets), viewport, insets);
}

function placeCard(island: IslandSpot | null, viewport: Viewport, layout: CardLayoutMode, workspace: boolean, insets: SafeInsets): CardPlacement {
  const safeLeft = Math.max(0, insets.left);
  const safeRight = Math.max(0, insets.right);
  const safeTop = Math.max(0, insets.top);
  const safeBottom = Math.max(0, insets.bottom);
  const usableWidth = Math.max(280, viewport.width - safeLeft - safeRight - MARGIN * 2);
  const width = Math.min(WIDTH_BY_LAYOUT[layout], usableWidth);
  const minX = safeLeft + MARGIN;
  const maxX = Math.max(minX, viewport.width - safeRight - width - MARGIN);
  const centeredLeft = Math.round(minX + (maxX - minX) / 2);
  const edgeBottom = safeBottom + MARGIN;
  const reserveBottom = safeBottom + BOTTOM_RESERVE;
  const minTop = safeTop + MARGIN;

  if (!island) {
    const top = Math.max(minTop, Math.round(Math.min(viewport.height * WORKSPACE_TOP_RATIO, WORKSPACE_TOP_MAX)));
    return { left: centeredLeft, width, top, maxHeight: clampedHeight(viewport, top, reserveBottom), centered: true };
  }

  const atBottom = island.y > viewport.height * 0.55;
  if (atBottom) {
    const top = Math.max(minTop, Math.round(Math.min(viewport.height * 0.08, 64)));
    const maxHeight = Math.max(MIN_HEIGHT, island.y - GAP - top);
    return { left: centeredLeft, width, top, maxHeight, centered: true };
  }

  const onSide = !island.expanded && island.width < 100 && island.height > 100;
  if (onSide) {
    const top = Math.max(minTop, Math.round(Math.min(viewport.height * WORKSPACE_TOP_RATIO, WORKSPACE_TOP_MAX)));
    const onLeft = island.x < viewport.width / 2;
    const minLeft = onLeft ? Math.max(minX, island.x + island.width + GAP) : minX;
    const room = onLeft ? viewport.width - safeRight - MARGIN - minLeft : island.x - GAP - minX;
    const sideWidth = room >= SIDE_MIN_WIDTH ? Math.min(width, room) : width;
    const sideMaxX = Math.max(minX, viewport.width - safeRight - sideWidth - MARGIN);
    const sideCentered = Math.round(minX + (sideMaxX - minX) / 2);
    const maxLeft = onLeft ? sideMaxX : Math.min(sideMaxX, island.x - GAP - sideWidth);
    const left = Math.round(Math.min(Math.max(sideCentered, minLeft), Math.max(minLeft, maxLeft)));
    return { left, width: sideWidth, top, maxHeight: clampedHeight(viewport, top, reserveBottom), centered: true };
  }

  const below = Math.max(island.y + island.height + GAP, minTop);

  if (workspace) {
    const preferredTop = Math.max(minTop, Math.round(Math.min(viewport.height * WORKSPACE_TOP_RATIO, WORKSPACE_TOP_MAX)));
    const top = Math.max(below, preferredTop);
    if (viewport.height - top - reserveBottom >= MIN_HEIGHT) {
      return { left: centeredLeft, width, top, maxHeight: clampedHeight(viewport, top, reserveBottom), centered: true };
    }
  }

  if (!island.expanded) {
    const comfortableTop = Math.max(minTop, Math.min(CLOSED_TOP_MAX, Math.round(viewport.height * CLOSED_TOP_RATIO)));
    const top = Math.max(below, comfortableTop);
    if (viewport.height - top - edgeBottom >= ROOM_BELOW) {
      const left = Math.round(Math.min(Math.max(island.x + island.width / 2 - width / 2, minX), maxX));
      return { left, width, top, maxHeight: clampedHeight(viewport, top, edgeBottom), centered: false };
    }
  }

  if (viewport.height - below - edgeBottom >= ROOM_BELOW) {
    const left = Math.round(Math.min(Math.max(island.x + island.width / 2 - width / 2, minX), maxX));
    return { left, width, top: below, maxHeight: clampedHeight(viewport, below, edgeBottom), centered: false };
  }

  const sideTop = Math.max(minTop, Math.min(island.y + MARGIN, WORKSPACE_TOP_MAX));
  const rightLeft = island.x + island.width + GAP;
  const rightRoom = viewport.width - safeRight - MARGIN - rightLeft;
  const leftRoom = island.x - GAP - minX;
  const beside = (onRight: boolean): CardPlacement => {
    const sideWidth = Math.min(width, onRight ? rightRoom : leftRoom);
    const left = onRight ? rightLeft : island.x - GAP - sideWidth;
    return { left: Math.round(left), width: Math.floor(sideWidth), top: sideTop, maxHeight: clampedHeight(viewport, sideTop, edgeBottom), centered: false };
  };
  if (rightRoom >= SIDE_MIN_WIDTH) return beside(true);
  if (leftRoom >= SIDE_MIN_WIDTH) return beside(false);

  if (viewport.height - below - edgeBottom >= MIN_HEIGHT) {
    const left = Math.round(Math.min(Math.max(island.x + island.width / 2 - width / 2, minX), maxX));
    return { left, width, top: below, maxHeight: clampedHeight(viewport, below, edgeBottom), centered: false };
  }
  if (Math.max(rightRoom, leftRoom) >= NARROW_MIN_WIDTH) return beside(rightRoom >= leftRoom);

  const fallbackTop = Math.max(minTop, viewport.height - reserveBottom - Math.min(460, viewport.height - reserveBottom - minTop));
  return { left: centeredLeft, width, top: fallbackTop, maxHeight: clampedHeight(viewport, fallbackTop, reserveBottom), centered: true };
}
