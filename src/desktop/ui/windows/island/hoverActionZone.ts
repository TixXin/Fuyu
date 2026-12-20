export type PointerSample = {
  x: number;
  y: number;
  at: number;
};

export type PointerTrail = {
  prev: PointerSample | null;
  curr: PointerSample | null;
};

export const EMPTY_POINTER_TRAIL: PointerTrail = {
  prev: null,
  curr: null,
};

export type ActionRect = {
  left: number;
  top: number;
  right: number;
  bottom: number;
};

export type HoverZoneIntent = "action" | "heading-to-action" | "probing" | "main";

export const ACTION_ZONE_PAD_X = 10;
export const ACTION_ZONE_PAD_Y = 6;
export const HEADING_WINDOW_MS = 260;
export const HEADING_MIN_DELTA_PX = 2;
export const ACTION_ZONE_PROBE_MS = 220;
export const ACTION_ZONE_RECHECK_MS = 100;

export const ACTION_ZONE_HOVER_SELECTOR = [
  "[data-hover-zone='actions']:hover",
  ".plugin-notification-action:hover",
  ".first-hint__actions:hover",
  ".island-message-preview--scroll:hover",
  ".message-banner:hover",
  ".message-banner__actions:hover",
  ".island-hover-preview__actions:hover",
  ".island__collapsed button:not(.island__open-button):hover",
  ".island:hover .island-taskbar-handle--armed",
  ".island-resize--bar.glow-l",
  ".island-resize--bar.glow-r",
].join(", ");

export const NOTICE_ACTION_HOVER_SELECTOR = [
  "[data-hover-zone='actions']:hover",
  ".plugin-notification-action:hover",
  ".first-hint__actions:hover",
  ".island-message-preview--scroll:hover",
  ".message-banner:hover",
  ".message-banner__actions:hover",
  ".island-hover-preview__actions:hover",
  ".island:hover .island-taskbar-handle--armed",
  ".island__quiet-button:hover",
].join(", ");

export const ACTION_ZONE_TARGET_SELECTOR = [
  ".island__collapsed [data-hover-zone='actions']",
  ".island__collapsed .plugin-notification-action",
  ".island__collapsed .first-hint__actions",
  ".island__collapsed .island-message-preview--scroll",
  ".message-banner",
].join(", ");

function squaredDistanceToRect(x: number, y: number, rect: ActionRect): number {
  const dx = x < rect.left ? rect.left - x : x > rect.right ? x - rect.right : 0;
  const dy = y < rect.top ? rect.top - y : y > rect.bottom ? y - rect.bottom : 0;
  return dx * dx + dy * dy;
}

export function advancePointerTrail(trail: PointerTrail, next: PointerSample): PointerTrail {
  const { prev, curr } = trail;
  if (!curr || next.at - curr.at > HEADING_WINDOW_MS) {
    return { prev: null, curr: next };
  }
  const stepX = next.x - curr.x;
  const stepY = next.y - curr.y;
  const stepDistSq = stepX * stepX + stepY * stepY;
  if (stepDistSq === 0) return trail;
  if (!prev || next.at - prev.at > HEADING_WINDOW_MS) {
    return { prev: curr, curr: next };
  }
  const prevDx = curr.x - prev.x;
  const prevDy = curr.y - prev.y;
  if (prevDx * stepX + prevDy * stepY < 0) {
    return { prev: curr, curr: next };
  }
  if (stepDistSq >= HEADING_MIN_DELTA_PX * HEADING_MIN_DELTA_PX) {
    return { prev: curr, curr: next };
  }
  return { prev, curr: next };
}

export function resolveHoverExpandDelay(
  delayMs: number,
  hasActionZones: boolean,
  elapsedMs = 0,
): number {
  if (!hasActionZones) return delayMs;
  const remainingProbe = Math.max(0, ACTION_ZONE_PROBE_MS - Math.max(0, elapsedMs));
  return Math.max(delayMs, remainingProbe);
}

export function isPointInActionZone(
  point: Pick<PointerSample, "x" | "y">,
  rects: readonly ActionRect[],
  padX = ACTION_ZONE_PAD_X,
  padY = ACTION_ZONE_PAD_Y,
): boolean {
  for (const rect of rects) {
    if (rect.right <= rect.left || rect.bottom <= rect.top) continue;
    if (
      point.x >= rect.left - padX
      && point.x <= rect.right + padX
      && point.y >= rect.top - padY
      && point.y <= rect.bottom + padY
    ) {
      return true;
    }
  }
  return false;
}

export function isHeadingTowardActionZone(
  prev: PointerSample | null,
  curr: PointerSample | null,
  rects: readonly ActionRect[],
  now: number,
): boolean {
  if (!prev || !curr || rects.length === 0) return false;
  if (now - curr.at > HEADING_WINDOW_MS) return false;
  const dx = curr.x - prev.x;
  const dy = curr.y - prev.y;
  if (dx * dx + dy * dy < HEADING_MIN_DELTA_PX * HEADING_MIN_DELTA_PX) return false;
  for (const rect of rects) {
    if (rect.right <= rect.left || rect.bottom <= rect.top) continue;
    const prevDist = squaredDistanceToRect(prev.x, prev.y, rect);
    const currDist = squaredDistanceToRect(curr.x, curr.y, rect);
    if (currDist + 4 < prevDist) return true;
  }
  return false;
}

export function classifyHoverIntent({
  overSelector,
  point,
  prevPoint,
  actionRects,
  now,
  hoverEnteredAt = null,
}: {
  overSelector: boolean;
  point: PointerSample | null;
  prevPoint: PointerSample | null;
  actionRects: readonly ActionRect[];
  now: number;
  hoverEnteredAt?: number | null;
}): HoverZoneIntent {
  if (overSelector) return "action";
  if (actionRects.length === 0) return "main";
  if (point && isPointInActionZone(point, actionRects)) return "action";
  if (isHeadingTowardActionZone(prevPoint, point, actionRects, now)) return "heading-to-action";
  if (hoverEnteredAt !== null && now - hoverEnteredAt < ACTION_ZONE_PROBE_MS) return "probing";
  return "main";
}

function collectActionRects(doc: Document): ActionRect[] {
  const nodes = doc.querySelectorAll<HTMLElement>(ACTION_ZONE_TARGET_SELECTOR);
  const rects: ActionRect[] = [];
  for (const node of nodes) {
    const box = node.getBoundingClientRect();
    if (box.width > 0 && box.height > 0) {
      rects.push({ left: box.left, top: box.top, right: box.right, bottom: box.bottom });
    }
  }
  return rects;
}

export function hasActionZoneTargets(doc: Document): boolean {
  return collectActionRects(doc).length > 0;
}

export function shouldDeferForActionZone(
  doc: Document,
  pointer: PointerTrail,
  now: number,
  { noticeOnly = false, hoverEnteredAt = null }: { noticeOnly?: boolean; hoverEnteredAt?: number | null } = {},
): boolean {
  const selector = noticeOnly ? NOTICE_ACTION_HOVER_SELECTOR : ACTION_ZONE_HOVER_SELECTOR;
  const overSelector = Boolean(doc.querySelector(selector));
  if (overSelector) return true;
  const actionRects = collectActionRects(doc);
  if (actionRects.length === 0) return false;
  return classifyHoverIntent({
    overSelector: false,
    point: pointer.curr,
    prevPoint: pointer.prev,
    actionRects,
    now,
    hoverEnteredAt,
  }) !== "main";
}
