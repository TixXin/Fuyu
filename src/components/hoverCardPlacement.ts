export const CARD_EDGE = 8;
export const CARD_OFFSET = 8;
const CURSOR_LEFT = 8;
const CURSOR_RIGHT = 22;

export type HorizontalBounds = { left: number; right: number };

export function cardLeft(
  center: number,
  width: number,
  viewport: number,
  pointerX: number | null,
  bounds?: HorizontalBounds,
) {
  const min = (bounds?.left ?? 0) + CARD_EDGE;
  const max = Math.max(min, (bounds?.right ?? viewport) - width - CARD_EDGE);
  const clamp = (left: number) => Math.min(Math.max(left, min), max);
  const left = clamp(center - width / 2);
  if (pointerX === null || left >= pointerX + CURSOR_RIGHT || left + width <= pointerX - CURSOR_LEFT) return left;
  const before = pointerX - CURSOR_LEFT - width;
  return before >= min ? before : clamp(pointerX + CURSOR_RIGHT);
}

export function cardTop(
  anchorTop: number,
  anchorBottom: number,
  height: number,
  bottomLimit: number,
  minTop?: number,
) {
  const below = anchorBottom + CARD_OFFSET;
  const above = anchorTop - CARD_OFFSET - height;
  if (minTop === undefined) {
    return below + height > bottomLimit && above >= 0 ? above : below;
  }
  if (below + height <= bottomLimit) return below;
  if (above >= minTop) return above;
  const spaceBelow = bottomLimit - below;
  const spaceAbove = anchorTop - CARD_OFFSET - minTop;
  const preferred = spaceAbove > spaceBelow ? minTop : bottomLimit - height;
  return Math.max(minTop, Math.min(Math.max(minTop, bottomLimit - height), preferred));
}
