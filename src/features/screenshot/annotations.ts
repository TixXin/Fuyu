import type { PixelRect, Point } from "./selection";

export type AnnotationTool = "rect" | "ellipse" | "line" | "arrow" | "pen" | "highlighter" | "text" | "mosaic" | "blur" | "spotlight" | "magnify" | "number";

export const ANNOTATION_TOOLS: readonly AnnotationTool[] = ["rect", "ellipse", "line", "arrow", "pen", "highlighter", "text", "mosaic", "blur", "spotlight", "magnify", "number"];

export const TOOL_KEYS: Record<AnnotationTool, string> = {
  rect: "R",
  ellipse: "E",
  line: "L",
  arrow: "A",
  pen: "P",
  highlighter: "H",
  text: "I",
  mosaic: "X",
  blur: "B",
  spotlight: "S",
  magnify: "Z",
  number: "N",
};

export function toolStyles(kind: AnnotationTool | "cover"): { color: boolean; level: boolean; fill: boolean; box: boolean } {
  if (kind === "cover") return { color: false, level: false, fill: false, box: false };
  return { color: kind !== "mosaic" && kind !== "blur" && kind !== "spotlight", level: kind !== "spotlight", fill: kind === "rect" || kind === "ellipse", box: kind === "text" };
}

export const FILLS = ["none", "soft", "solid"] as const;

export type Fill = (typeof FILLS)[number];

export function nextFill(fill: Fill): Fill {
  return FILLS[(FILLS.indexOf(fill) + 1) % FILLS.length];
}

export function isHexColor(value: unknown): value is string {
  return typeof value === "string" && /^#[0-9A-F]{6}$/i.test(value);
}

export const RECENT_COLORS = 5;

export function rememberColor(recent: readonly string[], color: string): string[] {
  const upper = color.toUpperCase();
  if ((ANNOTATION_COLORS as readonly string[]).includes(upper)) return [...recent];
  return [upper, ...recent.filter((item) => item !== upper)].slice(0, RECENT_COLORS);
}

export function textOn(color: string): string {
  if (!isHexColor(color)) return "#FFFFFF";
  const [red, green, blue] = [1, 3, 5].map((at) => parseInt(color.slice(at, at + 2), 16) / 255);
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue > 0.65 ? "#000000" : "#FFFFFF";
}

export function toolForKey(key: string): AnnotationTool | null {
  const upper = key.toUpperCase();
  return ANNOTATION_TOOLS.find((tool) => TOOL_KEYS[tool] === upper) ?? null;
}

export const ANNOTATION_COLORS = ["#FF3B30", "#FF9500", "#FFCC00", "#34C759", "#0A84FF", "#AF52DE", "#FFFFFF", "#000000"] as const;

export type StrokeLevel = 0 | 1 | 2;
export const STROKE_LEVELS: readonly StrokeLevel[] = [0, 1, 2];

const LINE = [2, 4, 8];
const TEXT = [16, 22, 32];
const BADGE = [11, 14, 18];

export type AnnotationStyle = { color: string; level: StrokeLevel; fill: Fill; box: boolean; recent: string[] };

export type ShapeAnnotation = { kind: "rect" | "ellipse" | "line" | "arrow" | "mosaic" | "blur" | "spotlight" | "magnify"; color: string; width: number; from: Point; to: Point; auto?: boolean; fill?: Exclude<Fill, "none"> };
export type StrokeAnnotation = { kind: "pen" | "highlighter"; color: string; width: number; points: Point[] };
export type TextAnnotation = { kind: "text"; color: string; size: number; at: Point; text: string; box?: boolean };
export type NumberAnnotation = { kind: "number"; color: string; size: number; at: Point; value: number };
export type CoverAnnotation = { kind: "cover"; color: string; background: string; text: string; size: number; from: Point; to: Point };
export type Annotation = ShapeAnnotation | StrokeAnnotation | TextAnnotation | NumberAnnotation | CoverAnnotation;

export const lineWidth = (level: StrokeLevel, scale: number) => LINE[level] * scale;
export const textSize = (level: StrokeLevel, scale: number) => TEXT[level] * scale;
export const badgeRadius = (level: StrokeLevel, scale: number) => BADGE[level] * scale;
export const TEXT_LINE_HEIGHT = 1.3;
export const HIGHLIGHTER_FACTOR = 4;
export const mosaicBlock = (width: number) => Math.max(6, Math.round(width * 3));
export const blurRadius = (width: number) => Math.max(4, Math.round(width * 2));

export function snapLine(from: Point, to: Point): Point {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const step = Math.PI / 4;
  const angle = Math.round(Math.atan2(dy, dx) / step) * step;
  const length = dx * Math.cos(angle) + dy * Math.sin(angle);
  const round = (value: number) => Math.round(value * 1000) / 1000;
  return { x: round(from.x + Math.cos(angle) * length), y: round(from.y + Math.sin(angle) * length) };
}

export function nextNumber(items: readonly Annotation[]): number {
  return items.reduce((top, item) => (item.kind === "number" ? Math.max(top, item.value) : top), 0) + 1;
}

export function startAnnotation(tool: AnnotationTool, at: Point, style: AnnotationStyle, scale: number, items: readonly Annotation[]): Annotation | null {
  const width = lineWidth(style.level, scale);
  switch (tool) {
    case "rect":
    case "ellipse":
      return { kind: tool, color: style.color, width, from: at, to: at, ...(style.fill === "none" ? {} : { fill: style.fill }) };
    case "line":
    case "arrow":
    case "mosaic":
    case "blur":
    case "spotlight":
    case "magnify":
      return { kind: tool, color: style.color, width, from: at, to: at };
    case "pen":
      return { kind: "pen", color: style.color, width, points: [at] };
    case "highlighter":
      return { kind: "highlighter", color: style.color, width: width * HIGHLIGHTER_FACTOR, points: [at] };
    case "number":
      return { kind: "number", color: style.color, size: badgeRadius(style.level, scale), at, value: nextNumber(items) };
    case "text":
      return null;
  }
}

export function extendAnnotation(annotation: Annotation, to: Point, snap = false): Annotation {
  switch (annotation.kind) {
    case "pen":
    case "highlighter": {
      const last = annotation.points[annotation.points.length - 1];
      if (last && Math.hypot(to.x - last.x, to.y - last.y) < 1) return annotation;
      return { ...annotation, points: [...annotation.points, to] };
    }
    case "text":
    case "number":
    case "cover":
      return annotation;
    case "line":
      return { ...annotation, to: snap ? snapLine(annotation.from, to) : to };
    default:
      return { ...annotation, to };
  }
}

export function isMeaningful(annotation: Annotation): boolean {
  switch (annotation.kind) {
    case "rect":
    case "ellipse":
    case "mosaic":
    case "blur":
    case "spotlight":
    case "magnify": {
      const rect = normalizedRect(annotation.from, annotation.to);
      return rect.width >= 3 && rect.height >= 3;
    }
    case "line":
    case "arrow":
      return Math.hypot(annotation.to.x - annotation.from.x, annotation.to.y - annotation.from.y) >= 4;
    case "pen":
    case "highlighter":
      return annotation.points.length >= 2;
    case "text":
    case "cover":
      return annotation.text.trim().length > 0;
    case "number":
      return true;
  }
}

export const MAGNIFY = 2;

export function magnifiedSource(frame: PixelRect): PixelRect {
  const width = frame.width / MAGNIFY;
  const height = frame.height / MAGNIFY;
  return { x: frame.x + (frame.width - width) / 2, y: frame.y + (frame.height - height) / 2, width, height };
}

export function normalizedRect(a: Point, b: Point): PixelRect {
  return { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), width: Math.abs(b.x - a.x), height: Math.abs(b.y - a.y) };
}

export function arrowGeometry(from: Point, to: Point, width: number) {
  const length = Math.hypot(to.x - from.x, to.y - from.y) || 1;
  const head = Math.min(Math.max(10, width * 4), length / 2);
  const ux = (to.x - from.x) / length;
  const uy = (to.y - from.y) / length;
  const base = { x: to.x - ux * head, y: to.y - uy * head };
  const half = head * 0.5;
  return {
    tip: to,
    left: { x: base.x - uy * half, y: base.y + ux * half },
    right: { x: base.x + uy * half, y: base.y - ux * half },
    base,
  };
}

export type AnnotationHistory = { items: readonly Annotation[]; past: readonly (readonly Annotation[])[]; future: readonly (readonly Annotation[])[] };

export const EMPTY_HISTORY: AnnotationHistory = { items: [], past: [], future: [] };

export function commitItems(history: AnnotationHistory, items: readonly Annotation[]): AnnotationHistory {
  return items === history.items ? history : { items, past: [...history.past, history.items], future: [] };
}

export function addAnnotation(history: AnnotationHistory, annotation: Annotation): AnnotationHistory {
  return commitItems(history, [...history.items, annotation]);
}

export function addAnnotations(history: AnnotationHistory, annotations: readonly Annotation[]): AnnotationHistory {
  return annotations.length === 0 ? history : commitItems(history, [...history.items, ...annotations]);
}

export function removeAnnotations(history: AnnotationHistory, annotations: readonly Annotation[]): AnnotationHistory {
  const gone = new Set(annotations);
  return history.items.some((item) => gone.has(item)) ? commitItems(history, history.items.filter((item) => !gone.has(item))) : history;
}

export function removeAnnotation(history: AnnotationHistory, annotation: Annotation): AnnotationHistory {
  return history.items.includes(annotation) ? commitItems(history, history.items.filter((item) => item !== annotation)) : history;
}

export function replaceAnnotation(history: AnnotationHistory, annotation: Annotation, next: Annotation): AnnotationHistory {
  return annotation !== next && history.items.includes(annotation) ? commitItems(history, history.items.map((item) => (item === annotation ? next : item))) : history;
}

export function autoMosaicAt(items: readonly Annotation[], point: Point): Annotation | null {
  for (let index = items.length - 1; index >= 0; index -= 1) {
    const item = items[index];
    if (item.kind !== "mosaic" || !item.auto) continue;
    const rect = normalizedRect(item.from, item.to);
    if (point.x >= rect.x && point.x <= rect.x + rect.width && point.y >= rect.y && point.y <= rect.y + rect.height) return item;
  }
  return null;
}

export function undoAnnotation(history: AnnotationHistory): AnnotationHistory {
  const previous = history.past[history.past.length - 1];
  return previous ? { items: previous, past: history.past.slice(0, -1), future: [...history.future, history.items] } : history;
}

export function redoAnnotation(history: AnnotationHistory): AnnotationHistory {
  const next = history.future[history.future.length - 1];
  return next ? { items: next, past: [...history.past, history.items], future: history.future.slice(0, -1) } : history;
}

function grow(rect: PixelRect, by: number): PixelRect {
  return { x: rect.x - by, y: rect.y - by, width: rect.width + by * 2, height: rect.height + by * 2 };
}

function pointsBox(points: readonly Point[]): PixelRect {
  const xs = points.map((point) => point.x);
  const ys = points.map((point) => point.y);
  return normalizedRect({ x: Math.min(...xs), y: Math.min(...ys) }, { x: Math.max(...xs), y: Math.max(...ys) });
}

export function annotationBounds(item: Annotation): PixelRect {
  switch (item.kind) {
    case "rect":
    case "ellipse":
    case "magnify":
      return grow(normalizedRect(item.from, item.to), item.width);
    case "mosaic":
    case "blur":
    case "spotlight":
    case "cover":
      return grow(normalizedRect(item.from, item.to), 1);
    case "line":
      return grow(normalizedRect(item.from, item.to), item.width);
    case "arrow":
      return grow(normalizedRect(item.from, item.to), Math.max(10, item.width * 4) + item.width);
    case "pen":
    case "highlighter":
      return grow(pointsBox(item.points), item.width);
    case "text": {
      const lines = item.text.split("\n");
      const longest = Math.max(...lines.map((line) => [...line].length));
      return grow({ x: item.at.x, y: item.at.y, width: longest * item.size * 1.1, height: lines.length * item.size * TEXT_LINE_HEIGHT }, item.size * 0.5);
    }
    case "number":
      return grow({ x: item.at.x, y: item.at.y, width: 0, height: 0 }, item.size + 2);
  }
}

export function annotationArea(items: readonly Annotation[], selection: PixelRect): PixelRect | null {
  if (items.length === 0) return null;
  if (items.some((item) => item.kind === "spotlight")) return selection;
  const boxes = items.map(annotationBounds);
  const left = Math.max(selection.x, Math.floor(Math.min(...boxes.map((box) => box.x))));
  const top = Math.max(selection.y, Math.floor(Math.min(...boxes.map((box) => box.y))));
  const right = Math.min(selection.x + selection.width, Math.ceil(Math.max(...boxes.map((box) => box.x + box.width))));
  const bottom = Math.min(selection.y + selection.height, Math.ceil(Math.max(...boxes.map((box) => box.y + box.height))));
  return right > left && bottom > top ? { x: left, y: top, width: right - left, height: bottom - top } : null;
}
