import { DESKTOP_CANVAS_MARGIN, DESKTOP_CARD_GAP, DESKTOP_GRID_STEP } from "./constants.ts";
import type { DesktopWidgetRect } from "./types.ts";

export const DESKTOP_SNAP_THRESHOLD = 8;

export type DesktopArrangeGuideKind = "edge" | "center" | "canvas" | "gap";

export type DesktopArrangeGuide = {
  axis: "x" | "y";
  at: number;
  from: number;
  to: number;
  kind: DesktopArrangeGuideKind;
};

export type DesktopArrangeResult = {
  rect: DesktopWidgetRect;
  moved: boolean;
  rejected: boolean;
  guides: DesktopArrangeGuide[];
};

export type DesktopArrangeOptions = {
  origin?: DesktopWidgetRect;
  snap?: boolean;
  gap?: number;
  collisionGap?: number;
  threshold?: number;
};

type Canvas = { width: number; height: number };
type Limits = { minX: number; maxX: number; minY: number; maxY: number };

const EPSILON = 0.5;

function safeCanvas(canvas: Canvas): Canvas {
  return {
    width: Number.isFinite(canvas.width) && canvas.width > 0 ? canvas.width : 1280,
    height: Number.isFinite(canvas.height) && canvas.height > 0 ? canvas.height : 800,
  };
}

function limitsFor(canvas: Canvas, width: number, height: number): Limits {
  const maxX = Math.floor((canvas.width - width - DESKTOP_CANVAS_MARGIN) / DESKTOP_GRID_STEP) * DESKTOP_GRID_STEP;
  const maxY = Math.floor((canvas.height - height - DESKTOP_CANVAS_MARGIN) / DESKTOP_GRID_STEP) * DESKTOP_GRID_STEP;
  return {
    minX: DESKTOP_CANVAS_MARGIN,
    maxX: Math.max(DESKTOP_CANVAS_MARGIN, maxX),
    minY: DESKTOP_CANVAS_MARGIN,
    maxY: Math.max(DESKTOP_CANVAS_MARGIN, maxY),
  };
}

function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value));
}

export function desktopRectsCollide(a: DesktopWidgetRect, b: DesktopWidgetRect, gap = 0): boolean {
  return a.x < b.x + b.width + gap - EPSILON
    && b.x < a.x + a.width + gap - EPSILON
    && a.y < b.y + b.height + gap - EPSILON
    && b.y < a.y + a.height + gap - EPSILON;
}

function collidesAny(rect: DesktopWidgetRect, others: readonly DesktopWidgetRect[], gap: number): boolean {
  return others.some((other) => desktopRectsCollide(rect, other, gap));
}

function snapAxis(
  raw: number,
  size: number,
  spans: readonly [number, number][],
  min: number,
  max: number,
  gap: number,
  threshold: number,
): number {
  const targets = [min, max];
  for (const [start, end] of spans) {
    targets.push(start, end - size, end + gap, start - gap - size);
  }
  let best: number | null = null;
  for (const target of targets) {
    if (target < min || target > max) continue;
    const distance = Math.abs(target - raw);
    if (distance <= threshold && (best === null || distance < Math.abs(best - raw))) best = target;
  }
  return clamp(best ?? Math.round(raw / DESKTOP_GRID_STEP) * DESKTOP_GRID_STEP, min, max);
}

function axisCandidates(
  desired: number,
  size: number,
  spans: readonly [number, number][],
  min: number,
  max: number,
  gap: number,
): number[] {
  const out = new Set<number>([desired, min, max]);
  for (const [start, end] of spans) {
    for (const value of [end + gap, start - gap - size]) {
      out.add(Math.floor(value / DESKTOP_GRID_STEP) * DESKTOP_GRID_STEP);
      out.add(Math.ceil(value / DESKTOP_GRID_STEP) * DESKTOP_GRID_STEP);
    }
  }
  return [...out].filter((value) => value >= min && value <= max);
}

const xSpans = (rects: readonly DesktopWidgetRect[]) => rects.map((r): [number, number] => [r.x, r.x + r.width]);
const ySpans = (rects: readonly DesktopWidgetRect[]) => rects.map((r): [number, number] => [r.y, r.y + r.height]);

export function findNearestFreeDesktopRect(
  desired: DesktopWidgetRect,
  others: readonly DesktopWidgetRect[],
  canvas: Canvas,
  gap = DESKTOP_CARD_GAP,
): DesktopWidgetRect | null {
  const limits = limitsFor(safeCanvas(canvas), desired.width, desired.height);
  const startX = clamp(desired.x, limits.minX, limits.maxX);
  const startY = clamp(desired.y, limits.minY, limits.maxY);
  for (const spacing of gap > 0 ? [gap, 0] : [0]) {
    const xs = axisCandidates(startX, desired.width, xSpans(others), limits.minX, limits.maxX, spacing);
    const ys = axisCandidates(startY, desired.height, ySpans(others), limits.minY, limits.maxY, spacing);
    const candidates: { x: number; y: number; distance: number }[] = [];
    for (const x of xs) {
      for (const y of ys) {
        candidates.push({ x, y, distance: (x - desired.x) ** 2 + (y - desired.y) ** 2 });
      }
    }
    candidates.sort((a, b) => a.distance - b.distance || a.y - b.y || a.x - b.x);
    for (const { x, y } of candidates) {
      const rect = { x, y, width: desired.width, height: desired.height };
      if (!collidesAny(rect, others, spacing)) return rect;
    }
  }
  return null;
}

function pushGuide(guides: DesktopArrangeGuide[], guide: DesktopArrangeGuide) {
  const same = guides.find((g) => g.axis === guide.axis && Math.abs(g.at - guide.at) < EPSILON);
  if (!same) {
    guides.push(guide);
    return;
  }
  same.from = Math.min(same.from, guide.from);
  same.to = Math.max(same.to, guide.to);
  if (same.kind === "canvas") same.kind = guide.kind;
}

function pairGuides(guides: DesktopArrangeGuide[], rect: DesktopWidgetRect, other: DesktopWidgetRect, gap: number) {
  const right = rect.x + rect.width;
  const bottom = rect.y + rect.height;
  const oRight = other.x + other.width;
  const oBottom = other.y + other.height;
  const spanY = { from: Math.min(rect.y, other.y), to: Math.max(bottom, oBottom) };
  const spanX = { from: Math.min(rect.x, other.x), to: Math.max(right, oRight) };
  for (const a of [rect.x, right]) {
    for (const b of [other.x, oRight]) {
      if (Math.abs(a - b) < EPSILON) pushGuide(guides, { axis: "x", at: a, ...spanY, kind: "edge" });
    }
  }
  for (const a of [rect.y, bottom]) {
    for (const b of [other.y, oBottom]) {
      if (Math.abs(a - b) < EPSILON) pushGuide(guides, { axis: "y", at: a, ...spanX, kind: "edge" });
    }
  }
  if (Math.abs(rect.x + rect.width / 2 - (other.x + other.width / 2)) < EPSILON) {
    pushGuide(guides, { axis: "x", at: rect.x + rect.width / 2, ...spanY, kind: "center" });
  }
  if (Math.abs(rect.y + rect.height / 2 - (other.y + other.height / 2)) < EPSILON) {
    pushGuide(guides, { axis: "y", at: rect.y + rect.height / 2, ...spanX, kind: "center" });
  }
  const overlapY = { from: Math.max(rect.y, other.y), to: Math.min(bottom, oBottom) };
  const overlapX = { from: Math.max(rect.x, other.x), to: Math.min(right, oRight) };
  if (overlapY.to > overlapY.from) {
    if (Math.abs(rect.x - (oRight + gap)) < EPSILON) pushGuide(guides, { axis: "x", at: oRight + gap / 2, ...overlapY, kind: "gap" });
    if (Math.abs(other.x - (right + gap)) < EPSILON) pushGuide(guides, { axis: "x", at: right + gap / 2, ...overlapY, kind: "gap" });
  }
  if (overlapX.to > overlapX.from) {
    if (Math.abs(rect.y - (oBottom + gap)) < EPSILON) pushGuide(guides, { axis: "y", at: oBottom + gap / 2, ...overlapX, kind: "gap" });
    if (Math.abs(other.y - (bottom + gap)) < EPSILON) pushGuide(guides, { axis: "y", at: bottom + gap / 2, ...overlapX, kind: "gap" });
  }
}

export function desktopArrangeGuides(
  rect: DesktopWidgetRect,
  others: readonly DesktopWidgetRect[],
  canvas: Canvas,
  gap = DESKTOP_CARD_GAP,
): DesktopArrangeGuide[] {
  const guides: DesktopArrangeGuide[] = [];
  const size = safeCanvas(canvas);
  const limits = limitsFor(size, rect.width, rect.height);
  for (const other of others) pairGuides(guides, rect, other, gap);
  const right = rect.x + rect.width;
  const bottom = rect.y + rect.height;
  if (rect.x <= limits.minX) pushGuide(guides, { axis: "x", at: rect.x, from: 0, to: size.height, kind: "canvas" });
  if (rect.x >= limits.maxX && limits.maxX > limits.minX) {
    pushGuide(guides, { axis: "x", at: right, from: 0, to: size.height, kind: "canvas" });
  }
  if (rect.y <= limits.minY) pushGuide(guides, { axis: "y", at: rect.y, from: 0, to: size.width, kind: "canvas" });
  if (rect.y >= limits.maxY && limits.maxY > limits.minY) {
    pushGuide(guides, { axis: "y", at: bottom, from: 0, to: size.width, kind: "canvas" });
  }
  return guides;
}

export function arrangeDesktopRect(
  desired: DesktopWidgetRect,
  others: readonly DesktopWidgetRect[],
  canvas: Canvas,
  options: DesktopArrangeOptions = {},
): DesktopArrangeResult {
  const gap = options.gap ?? DESKTOP_CARD_GAP;
  const collisionGap = options.collisionGap ?? gap;
  const threshold = options.threshold ?? DESKTOP_SNAP_THRESHOLD;
  const size = safeCanvas(canvas);
  const limits = limitsFor(size, desired.width, desired.height);
  const snap = options.snap !== false;
  const x = snap
    ? snapAxis(desired.x, desired.width, xSpans(others), limits.minX, limits.maxX, gap, threshold)
    : clamp(desired.x, limits.minX, limits.maxX);
  const y = snap
    ? snapAxis(desired.y, desired.height, ySpans(others), limits.minY, limits.maxY, gap, threshold)
    : clamp(desired.y, limits.minY, limits.maxY);
  const landing = { x, y, width: desired.width, height: desired.height };
  if (!collidesAny(landing, others, collisionGap)) {
    return { rect: landing, moved: false, rejected: false, guides: desktopArrangeGuides(landing, others, size, gap) };
  }
  const free = findNearestFreeDesktopRect(landing, others, size, gap);
  if (free) {
    return { rect: free, moved: true, rejected: false, guides: desktopArrangeGuides(free, others, size, gap) };
  }
  return { rect: options.origin ?? landing, moved: false, rejected: true, guides: [] };
}

export function resolveDesktopLayout(
  entries: readonly { id: string; rect: DesktopWidgetRect }[],
  canvas: Canvas,
): Map<string, DesktopWidgetRect> {
  const placed: DesktopWidgetRect[] = [];
  const result = new Map<string, DesktopWidgetRect>();
  for (const entry of entries) {
    const arranged = arrangeDesktopRect(entry.rect, placed, canvas, { snap: false, collisionGap: 0 });
    const rect = arranged.rejected ? entry.rect : arranged.rect;
    placed.push(rect);
    result.set(entry.id, rect);
  }
  return result;
}
