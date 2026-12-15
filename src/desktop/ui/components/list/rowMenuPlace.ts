export type RowMenuArea = {
  top: number;
  bottom: number;
  left: number;
  right: number;
};

export type RowMenuAnchor = {
  top: number;
  bottom: number;
  left: number;
  right: number;
};

export type RowMenuAlign = "start" | "end";

export type RowMenuPosition = {
  left: number;
  top: number;
  maxHeight: number;
  width: number;
};

const MENU_GAP = 4;
const MIN_SIDE_SPACE = 100;

export function computeRowMenuPosition({
  anchor,
  area,
  contentHeight,
  preferredWidth,
  align = "end",
}: {
  anchor: RowMenuAnchor;
  area: RowMenuArea;
  contentHeight: number;
  preferredWidth: number;
  align?: RowMenuAlign;
}): RowMenuPosition {
  const areaWidth = Math.max(0, area.right - area.left);
  const width = areaWidth > 0 ? Math.min(preferredWidth, areaWidth) : preferredWidth;
  const maxLeft = Math.max(area.left, area.right - width);
  const rawLeft = align === "start" ? anchor.left : anchor.right - width;
  const left = Math.max(area.left, Math.min(rawLeft, maxLeft));

  const areaHeight = Math.max(0, area.bottom - area.top);
  const belowTop = anchor.bottom + MENU_GAP;
  const spaceBelow = Math.max(0, area.bottom - belowTop);
  const spaceAbove = Math.max(0, anchor.top - MENU_GAP - area.top);

  if (contentHeight <= spaceBelow) {
    return { left, top: belowTop, maxHeight: areaHeight, width };
  }
  if (contentHeight <= spaceAbove) {
    return { left, top: anchor.top - MENU_GAP - contentHeight, maxHeight: areaHeight, width };
  }
  if (Math.max(spaceBelow, spaceAbove) >= MIN_SIDE_SPACE) {
    if (spaceBelow >= spaceAbove) {
      return { left, top: belowTop, maxHeight: spaceBelow, width };
    }
    return { left, top: area.top, maxHeight: spaceAbove, width };
  }
  return {
    left,
    top: Math.max(area.top, area.bottom - contentHeight),
    maxHeight: areaHeight,
    width,
  };
}
