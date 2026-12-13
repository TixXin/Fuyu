import {
  DEFAULT_DESKTOP_OPACITY,
  MAX_DESKTOP_OPACITY,
  MIN_DESKTOP_OPACITY,
  clampDesktopOpacity,
  normalizeAppearance,
  normalizeWidgetConfig,
  updateDesktopWidgetAppearance,
  updateDesktopWidgetConfig,
} from "./appearance.ts";
import { arrangeDesktopRect } from "./arrange.ts";
import {
  DESKTOP_CANVAS_MARGIN,
  DESKTOP_CARD_GAP,
  DESKTOP_GRID_STEP,
  MAX_DESKTOP_HEIGHT,
  MAX_DESKTOP_WIDTH,
  MIN_DESKTOP_HEIGHT,
  MIN_DESKTOP_WIDTH,
} from "./constants.ts";
import {
  DESKTOP_RESIZE_DIRECTIONS,
  computeResizedRect,
  updateDesktopWidgetRect,
  type DesktopResizeBounds,
  type DesktopResizeDirection,
} from "./resize.ts";
import {
  STARTER_DESKTOP_WIDGETS,
  type DesktopWidgetItem,
  type DesktopWidgetSize,
  type DesktopWidgetsSettings,
} from "./types.ts";

export {
  DESKTOP_CANVAS_MARGIN,
  DESKTOP_CARD_GAP,
  DESKTOP_GRID_STEP,
  DESKTOP_RESIZE_DIRECTIONS,
  MAX_DESKTOP_HEIGHT,
  MAX_DESKTOP_WIDTH,
  MIN_DESKTOP_HEIGHT,
  MIN_DESKTOP_WIDTH,
  computeResizedRect,
  updateDesktopWidgetRect,
  type DesktopResizeBounds,
  type DesktopResizeDirection,
};

export {
  nextMonitorKey,
  requestedMonitorKeys,
  resolveWidgetMonitorKey,
  setDesktopWidgetMonitor,
  widgetsForMonitor,
} from "./monitors.ts";

export {
  DEFAULT_DESKTOP_OPACITY,
  MAX_DESKTOP_OPACITY,
  MIN_DESKTOP_OPACITY,
  clampDesktopOpacity,
  updateDesktopWidgetAppearance,
  updateDesktopWidgetConfig,
};

export const DESKTOP_WIDGET_BOX: Readonly<Record<DesktopWidgetSize, { width: number; height: number }>> = {
  s: { width: 208, height: 144 },
  m: { width: 320, height: 176 },
  l: { width: 320, height: 272 },
  w: { width: 480, height: 160 },
  xl: { width: 480, height: 304 },
};

const VALID_SIZES = new Set<DesktopWidgetSize>(["s", "m", "l", "w", "xl"]);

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

function starterSizeFor(id: string): DesktopWidgetSize {
  return STARTER_DESKTOP_WIDGETS.find((entry) => entry.id === id)?.defaultSize ?? "m";
}

function normalizeSize(raw: unknown, id: string): DesktopWidgetSize {
  return typeof raw === "string" && VALID_SIZES.has(raw as DesktopWidgetSize)
    ? (raw as DesktopWidgetSize)
    : starterSizeFor(id);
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
        ...(item.fresh === true ? { fresh: true as const } : {}),
      });
    }
  } else {
    widgets.push(...defaultDesktopWidgetItems());
  }
  return { enabled, monitorKey, locked, opacity, widgets };
}

function nextFreePlacement(
  existing: readonly DesktopWidgetItem[],
  size: DesktopWidgetSize,
  canvasWidth: number,
  canvasHeight: number,
): { x: number; y: number } {
  const { width, height } = desktopWidgetDimensions(size);
  const startX = snapToDesktopGrid(Math.max(DESKTOP_CANVAS_MARGIN, canvasWidth - width - 32));
  let y = 32;
  for (const item of existing) {
    const box = desktopWidgetDimensions(item.size, item);
    const sameColumn = Math.abs(item.x - startX) < width;
    if (sameColumn) {
      y = Math.max(y, item.y + box.height + DESKTOP_CARD_GAP);
    }
  }
  if (y + height + DESKTOP_CANVAS_MARGIN <= canvasHeight) {
    return clampDesktopWidgetPosition(startX, y, size, canvasWidth, canvasHeight);
  }
  const secondColX = snapToDesktopGrid(Math.max(DESKTOP_CANVAS_MARGIN, startX - width - DESKTOP_CARD_GAP));
  return clampDesktopWidgetPosition(secondColX, 32, size, canvasWidth, canvasHeight);
}

function siblingRects(settings: DesktopWidgetsSettings, exceptId: string | null, monitorKey: string | null) {
  return settings.widgets
    .filter((item) => item.id !== exceptId && (item.monitorKey ?? settings.monitorKey) === monitorKey)
    .map((item) => ({ x: item.x, y: item.y, ...desktopWidgetDimensions(item.size, item) }));
}

export function nextInstanceId(existing: readonly DesktopWidgetItem[], widgetId: string): string {
  const taken = new Set(existing.map((item) => item.id));
  if (!taken.has(widgetId)) return widgetId;
  let seq = 2;
  while (taken.has(`${widgetId}#${seq}`)) seq += 1;
  return `${widgetId}#${seq}`;
}

export function addDesktopWidgetInstance(
  settings: DesktopWidgetsSettings,
  widgetId: string,
  preferredSize?: DesktopWidgetSize,
  canvasWidth = 1280,
  canvasHeight = 800,
  pluginId?: string,
): DesktopWidgetsSettings {
  const size = preferredSize && VALID_SIZES.has(preferredSize) ? preferredSize : starterSizeFor(widgetId);
  const id = nextInstanceId(settings.widgets, widgetId);
  const desired = { ...nextFreePlacement(settings.widgets, size, canvasWidth, canvasHeight), ...desktopWidgetDimensions(size) };
  const arranged = arrangeDesktopRect(desired, siblingRects(settings, null, settings.monitorKey), { width: canvasWidth, height: canvasHeight });
  const pos = arranged.rejected ? desired : arranged.rect;
  const item: DesktopWidgetItem = {
    id,
    ...(id !== widgetId ? { widgetId } : {}),
    ...(pluginId ? { pluginId } : {}),
    size,
    x: pos.x,
    y: pos.y,
    ...(settings.monitorKey ? { monitorKey: settings.monitorKey } : {}),
    fresh: true,
  };
  return { ...settings, widgets: [...settings.widgets, item] };
}

export function removeDesktopWidgetInstance(
  settings: DesktopWidgetsSettings,
  instanceId: string,
): DesktopWidgetsSettings {
  if (!settings.widgets.some((item) => item.id === instanceId)) return settings;
  return { ...settings, widgets: settings.widgets.filter((item) => item.id !== instanceId) };
}

export function toggleDesktopWidget(
  settings: DesktopWidgetsSettings,
  widgetId: string,
  enabled: boolean,
  canvasWidth = 1280,
  canvasHeight = 800,
  pluginId?: string,
): DesktopWidgetsSettings {
  const exists = settings.widgets.some((item) => item.id === widgetId || widgetIdOf(item) === widgetId);
  if (!enabled) {
    if (!exists) return settings;
    return {
      ...settings,
      widgets: settings.widgets.filter((item) => item.id !== widgetId && widgetIdOf(item) !== widgetId),
    };
  }
  if (exists) return settings;
  return addDesktopWidgetInstance(settings, widgetId, undefined, canvasWidth, canvasHeight, pluginId);
}

export function updateDesktopWidgetPosition(
  settings: DesktopWidgetsSettings,
  instanceId: string,
  x: number,
  y: number,
  canvasWidth: number,
  canvasHeight: number,
): DesktopWidgetsSettings {
  return {
    ...settings,
    widgets: settings.widgets.map((item) => {
      if (item.id !== instanceId) return item;
      const clamped = clampDesktopWidgetPosition(x, y, item.size, canvasWidth, canvasHeight, item);
      const { fresh: _fresh, ...rest } = item;
      return { ...rest, x: clamped.x, y: clamped.y };
    }),
  };
}

export function updateDesktopWidgetDimensions(
  settings: DesktopWidgetsSettings,
  instanceId: string,
  width: number,
  height: number,
  canvasWidth: number,
  canvasHeight: number,
  bounds?: { minWidth?: number; minHeight?: number; maxWidth?: number; maxHeight?: number },
): DesktopWidgetsSettings {
  const minW = Math.max(MIN_DESKTOP_WIDTH, bounds?.minWidth ?? MIN_DESKTOP_WIDTH);
  const maxW = Math.min(MAX_DESKTOP_WIDTH, bounds?.maxWidth ?? MAX_DESKTOP_WIDTH);
  const minH = Math.max(MIN_DESKTOP_HEIGHT, bounds?.minHeight ?? MIN_DESKTOP_HEIGHT);
  const maxH = Math.min(MAX_DESKTOP_HEIGHT, bounds?.maxHeight ?? MAX_DESKTOP_HEIGHT);
  const nextW = clampDesktopDimension(width, minW, maxW);
  const nextH = clampDesktopDimension(height, minH, maxH);
  return {
    ...settings,
    widgets: settings.widgets.map((item) => {
      if (item.id !== instanceId) return item;
      const clamped = clampDesktopWidgetPosition(item.x, item.y, item.size, canvasWidth, canvasHeight, { width: nextW, height: nextH });
      return { ...item, width: nextW, height: nextH, x: clamped.x, y: clamped.y };
    }),
  };
}

export function cycleDesktopWidgetSize(
  settings: DesktopWidgetsSettings,
  instanceId: string,
  supportedSizes: readonly DesktopWidgetSize[],
  canvasWidth = 1280,
  canvasHeight = 800,
): DesktopWidgetsSettings {
  const usable = supportedSizes.filter((size) => VALID_SIZES.has(size));
  if (usable.length <= 1) return settings;
  return {
    ...settings,
    widgets: settings.widgets.map((item) => {
      if (item.id !== instanceId) return item;
      const index = usable.indexOf(item.size);
      const nextSize = usable[(index + 1) % usable.length] ?? item.size;
      const { width: _w, height: _h, ...rest } = item;
      const clamped = clampDesktopWidgetPosition(item.x, item.y, nextSize, canvasWidth, canvasHeight);
      const others = siblingRects(settings, item.id, item.monitorKey ?? settings.monitorKey);
      const desired = { ...clamped, ...desktopWidgetDimensions(nextSize) };
      const arranged = arrangeDesktopRect(desired, others, { width: canvasWidth, height: canvasHeight }, { snap: false });
      if (arranged.rejected) return item;
      return { ...rest, size: nextSize, x: arranged.rect.x, y: arranged.rect.y };
    }),
  };
}

export function resetDesktopWidgetLayout(
  settings: DesktopWidgetsSettings,
  canvasWidth = 1280,
  canvasHeight = 800,
): DesktopWidgetsSettings {
  const items = settings.widgets.length > 0
    ? settings.widgets.map((item) => ({ widgetId: widgetIdOf(item), pluginId: item.pluginId }))
    : [{ widgetId: "todos", pluginId: undefined }, { widgetId: "system-status", pluginId: undefined }];
  let next: DesktopWidgetsSettings = { ...settings, widgets: [] };
  for (const item of items) {
    next = addDesktopWidgetInstance(next, item.widgetId, undefined, canvasWidth, canvasHeight, item.pluginId);
  }
  return next;
}
