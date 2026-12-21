import {
  DEFAULT_DESKTOP_OPACITY,
  clampDesktopOpacity,
  normalizeAppearance,
  normalizeWidgetConfig,
} from "./appearance.ts";
import {
  DESKTOP_CANVAS_MARGIN,
  DESKTOP_CARD_GAP,
  DESKTOP_GRID_STEP,
  MAX_DESKTOP_HEIGHT,
  MAX_DESKTOP_WIDTH,
  MIN_DESKTOP_HEIGHT,
  MIN_DESKTOP_WIDTH,
} from "./constants.ts";
import { starterDesktopWidgetsFromManifest } from "./manifestCatalog.ts";
import type {
  DesktopWidgetItem,
  DesktopWidgetSize,
  DesktopWidgetsSettings,
} from "./types.ts";

export const DESKTOP_WIDGET_BOX: Readonly<Record<DesktopWidgetSize, { width: number; height: number }>> = {
  s: { width: 208, height: 144 },
  m: { width: 320, height: 176 },
  l: { width: 320, height: 272 },
  w: { width: 480, height: 160 },
  xl: { width: 480, height: 304 },
};

export const VALID_DESKTOP_WIDGET_SIZES: ReadonlySet<DesktopWidgetSize> = new Set<DesktopWidgetSize>([
  "s",
  "m",
  "l",
  "w",
  "xl",
]);

export function widgetIdOf(item: Pick<DesktopWidgetItem, "id" | "widgetId">): string {
  return item.widgetId && item.widgetId.trim() !== "" ? item.widgetId.trim() : item.id;
}

export function snapToDesktopGrid(value: number): number {
  if (!Number.isFinite(value)) return DESKTOP_CANVAS_MARGIN;
  return Math.round(value / DESKTOP_GRID_STEP) * DESKTOP_GRID_STEP;
}

export function clampDesktopDimension(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  const snapped = Math.round(value / DESKTOP_GRID_STEP) * DESKTOP_GRID_STEP;
  return Math.max(min, Math.min(max, snapped));
}

export function desktopWidgetDimensions(
  size: DesktopWidgetSize,
  custom?: Pick<DesktopWidgetItem, "width" | "height">,
): { width: number; height: number } {
  const base = DESKTOP_WIDGET_BOX[size] ?? DESKTOP_WIDGET_BOX.m;
  const width = typeof custom?.width === "number" && Number.isFinite(custom.width)
    ? clampDesktopDimension(custom.width, MIN_DESKTOP_WIDTH, MAX_DESKTOP_WIDTH)
    : base.width;
  const height = typeof custom?.height === "number" && Number.isFinite(custom.height)
    ? clampDesktopDimension(custom.height, MIN_DESKTOP_HEIGHT, MAX_DESKTOP_HEIGHT)
    : base.height;
  return { width, height };
}

export function clampDesktopWidgetPosition(
  x: number,
  y: number,
  size: DesktopWidgetSize,
  canvasWidth: number,
  canvasHeight: number,
  custom?: Pick<DesktopWidgetItem, "width" | "height">,
): { x: number; y: number } {
  const { width, height } = desktopWidgetDimensions(size, custom);
  const safeCanvasW = Number.isFinite(canvasWidth) && canvasWidth > 0 ? canvasWidth : 1280;
  const safeCanvasH = Number.isFinite(canvasHeight) && canvasHeight > 0 ? canvasHeight : 800;
  const maxX = Math.max(
    DESKTOP_CANVAS_MARGIN,
    Math.floor((safeCanvasW - width - DESKTOP_CANVAS_MARGIN) / DESKTOP_GRID_STEP) * DESKTOP_GRID_STEP,
  );
  const maxY = Math.max(
    DESKTOP_CANVAS_MARGIN,
    Math.floor((safeCanvasH - height - DESKTOP_CANVAS_MARGIN) / DESKTOP_GRID_STEP) * DESKTOP_GRID_STEP,
  );
  const clampedX = Math.max(DESKTOP_CANVAS_MARGIN, Math.min(maxX, snapToDesktopGrid(x)));
  const clampedY = Math.max(DESKTOP_CANVAS_MARGIN, Math.min(maxY, snapToDesktopGrid(y)));
  return { x: clampedX, y: clampedY };
}

export function defaultDesktopWidgetItems(canvasWidth = 1280, canvasHeight = 800): DesktopWidgetItem[] {
  const colX = snapToDesktopGrid(Math.max(DESKTOP_CANVAS_MARGIN, canvasWidth - DESKTOP_WIDGET_BOX.m.width - 32));
  const todosPos = clampDesktopWidgetPosition(colX, 32, "m", canvasWidth, canvasHeight);
  const systemY = todosPos.y + DESKTOP_WIDGET_BOX.m.height + DESKTOP_CARD_GAP;
  const systemPos = clampDesktopWidgetPosition(colX, systemY, "s", canvasWidth, canvasHeight);
  return [
    { id: "todos", size: "m", x: todosPos.x, y: todosPos.y },
    { id: "system-status", size: "s", x: systemPos.x, y: systemPos.y },
  ];
}

export const DEFAULT_DESKTOP_WIDGETS_SETTINGS: DesktopWidgetsSettings = {
  enabled: false,
  monitorKey: null,
  locked: false,
  opacity: DEFAULT_DESKTOP_OPACITY,
  widgets: defaultDesktopWidgetItems(),
};

const STARTER_DESKTOP_WIDGET_SIZES: ReadonlyMap<string, DesktopWidgetSize> = new Map(
  starterDesktopWidgetsFromManifest().map((entry) => [entry.id, entry.defaultSize]),
);

export function starterDesktopWidgetSizeFor(id: string): DesktopWidgetSize {
  return STARTER_DESKTOP_WIDGET_SIZES.get(id) ?? "m";
}

function normalizeSize(raw: unknown, id: string): DesktopWidgetSize {
  return typeof raw === "string" && VALID_DESKTOP_WIDGET_SIZES.has(raw as DesktopWidgetSize)
    ? (raw as DesktopWidgetSize)
    : starterDesktopWidgetSizeFor(id);
}

export function normalizeDesktopWidgetsSettings(raw: unknown): DesktopWidgetsSettings {
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) {
    return { ...DEFAULT_DESKTOP_WIDGETS_SETTINGS, widgets: defaultDesktopWidgetItems() };
  }
  const record = raw as Record<string, unknown>;
  const enabled = record.enabled === true;
  const monitorKey = typeof record.monitorKey === "string" && record.monitorKey.trim() !== ""
    ? record.monitorKey.trim()
    : null;
  const locked = record.locked === true;
  const opacity = typeof record.opacity === "number" ? clampDesktopOpacity(record.opacity) : DEFAULT_DESKTOP_OPACITY;
  const seen = new Set<string>();
  const widgets: DesktopWidgetItem[] = [];
  if (Array.isArray(record.widgets)) {
    for (const entry of record.widgets) {
      if (typeof entry !== "object" || entry === null || Array.isArray(entry)) continue;
      const item = entry as Record<string, unknown>;
      const id = typeof item.id === "string" ? item.id.trim() : "";
      if (!id || seen.has(id)) continue;
      seen.add(id);
      const widgetId = typeof item.widgetId === "string" && item.widgetId.trim() !== "" && item.widgetId.trim() !== id
        ? item.widgetId.trim()
        : undefined;
      const pluginId = typeof item.pluginId === "string" && item.pluginId.trim() !== ""
        ? item.pluginId.trim()
        : undefined;
      const size = normalizeSize(item.size, widgetId ?? id);
      const x = typeof item.x === "number" && Number.isFinite(item.x) ? snapToDesktopGrid(item.x) : DESKTOP_CANVAS_MARGIN;
      const y = typeof item.y === "number" && Number.isFinite(item.y) ? snapToDesktopGrid(item.y) : DESKTOP_CANVAS_MARGIN;
      const width = typeof item.width === "number" && Number.isFinite(item.width)
        ? clampDesktopDimension(item.width, MIN_DESKTOP_WIDTH, MAX_DESKTOP_WIDTH)
        : undefined;
      const height = typeof item.height === "number" && Number.isFinite(item.height)
        ? clampDesktopDimension(item.height, MIN_DESKTOP_HEIGHT, MAX_DESKTOP_HEIGHT)
        : undefined;
      const itemMonitorKey = typeof item.monitorKey === "string" && item.monitorKey.trim() !== ""
        ? item.monitorKey.trim()
        : undefined;
      const appearance = normalizeAppearance(item.appearance);
      const config = normalizeWidgetConfig(item.config);
      widgets.push({
        id,
        ...(widgetId ? { widgetId } : {}),
        ...(pluginId ? { pluginId } : {}),
        size,
        x: Math.max(0, x),
        y: Math.max(0, y),
        ...(width !== undefined ? { width } : {}),
        ...(height !== undefined ? { height } : {}),
        ...(itemMonitorKey ? { monitorKey: itemMonitorKey } : {}),
        ...(appearance ? { appearance } : {}),
        ...(config ? { config } : {}),
        ...(item.hidden === true ? { hidden: true } : {}),
        ...(item.fresh === true ? { fresh: true as const } : {}),
      });
    }
  } else {
    widgets.push(...defaultDesktopWidgetItems());
  }
  return { enabled, monitorKey, locked, opacity, widgets };
}

export function parseDesktopWidgetsSettings(raw: string | null | undefined): DesktopWidgetsSettings {
  if (typeof raw !== "string" || raw.trim() === "") return normalizeDesktopWidgetsSettings(null);
  try {
    return normalizeDesktopWidgetsSettings(JSON.parse(raw));
  } catch {
    return normalizeDesktopWidgetsSettings(null);
  }
}

export function serializeDesktopWidgetsSettings(settings: DesktopWidgetsSettings): string {
  return JSON.stringify(normalizeDesktopWidgetsSettings(settings));
}
