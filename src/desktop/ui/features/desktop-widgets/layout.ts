import {
  DEFAULT_DESKTOP_OPACITY,
  MAX_DESKTOP_OPACITY,
  MIN_DESKTOP_OPACITY,
  clampDesktopOpacity,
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
  DEFAULT_DESKTOP_WIDGETS_SETTINGS,
  DESKTOP_WIDGET_BOX,
  VALID_DESKTOP_WIDGET_SIZES,
  clampDesktopDimension,
  clampDesktopWidgetPosition,
  defaultDesktopWidgetItems,
  desktopWidgetDimensions,
  normalizeDesktopWidgetsSettings,
  parseDesktopWidgetsSettings,
  serializeDesktopWidgetsSettings,
  snapToDesktopGrid,
  starterDesktopWidgetSizeFor,
  widgetIdOf,
} from "./model.ts";
import {
  DESKTOP_RESIZE_DIRECTIONS,
  computeResizedRect,
  updateDesktopWidgetRect,
  type DesktopResizeBounds,
  type DesktopResizeDirection,
} from "./resize.ts";
import { resolveWidgetMonitorKey } from "./monitors.ts";
import type {
  DesktopMonitorInfo,
  DesktopWidgetItem,
  DesktopWidgetRect,
  DesktopWidgetSize,
  DesktopWidgetsSettings,
} from "./types.ts";

export {
  DEFAULT_DESKTOP_OPACITY,
  DEFAULT_DESKTOP_WIDGETS_SETTINGS,
  DESKTOP_CANVAS_MARGIN,
  DESKTOP_CARD_GAP,
  DESKTOP_GRID_STEP,
  DESKTOP_RESIZE_DIRECTIONS,
  DESKTOP_WIDGET_BOX,
  MAX_DESKTOP_HEIGHT,
  MAX_DESKTOP_OPACITY,
  MAX_DESKTOP_WIDTH,
  MIN_DESKTOP_HEIGHT,
  MIN_DESKTOP_OPACITY,
  MIN_DESKTOP_WIDTH,
  clampDesktopDimension,
  clampDesktopOpacity,
  clampDesktopWidgetPosition,
  computeResizedRect,
  defaultDesktopWidgetItems,
  desktopWidgetDimensions,
  normalizeDesktopWidgetsSettings,
  parseDesktopWidgetsSettings,
  serializeDesktopWidgetsSettings,
  snapToDesktopGrid,
  updateDesktopWidgetAppearance,
  updateDesktopWidgetConfig,
  updateDesktopWidgetRect,
  widgetIdOf,
  type DesktopResizeBounds,
  type DesktopResizeDirection,
};

type MonitorList = readonly Pick<DesktopMonitorInfo, "key" | "isPrimary">[];

export {
  isOnHomeMonitor,
  monitorKeyForCopy,
  nextMonitorKey,
  requestedMonitorKeys,
  resolveWidgetMonitorKey,
  setDesktopWidgetMonitor,
  widgetsForMonitor,
} from "./monitors.ts";

function nextFreePlacement(
  siblings: readonly DesktopWidgetRect[],
  size: DesktopWidgetSize,
  canvasWidth: number,
  canvasHeight: number,
): { x: number; y: number } {
  const { width, height } = desktopWidgetDimensions(size);
  const startX = snapToDesktopGrid(Math.max(DESKTOP_CANVAS_MARGIN, canvasWidth - width - 32));
  let y = 32;
  for (const rect of siblings) {
    if (Math.abs(rect.x - startX) < width) {
      y = Math.max(y, rect.y + rect.height + DESKTOP_CARD_GAP);
    }
  }
  if (y + height + DESKTOP_CANVAS_MARGIN <= canvasHeight) {
    return clampDesktopWidgetPosition(startX, y, size, canvasWidth, canvasHeight);
  }
  const secondColX = snapToDesktopGrid(Math.max(DESKTOP_CANVAS_MARGIN, startX - width - DESKTOP_CARD_GAP));
  return clampDesktopWidgetPosition(secondColX, 32, size, canvasWidth, canvasHeight);
}

function siblingRects(
  settings: DesktopWidgetsSettings,
  exceptId: string | null,
  monitorKey: string | null | undefined,
  monitors: MonitorList,
): DesktopWidgetRect[] {
  const displayOf = (key: string | null | undefined) =>
    resolveWidgetMonitorKey({ monitorKey: key ?? undefined }, settings.monitorKey, monitors);
  const target = displayOf(monitorKey);
  return settings.widgets
    .filter((item) => item.hidden !== true && item.id !== exceptId && displayOf(item.monitorKey) === target)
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
  monitorKey: string | null = settings.monitorKey,
  monitors: MonitorList = [],
): DesktopWidgetsSettings {
  const size = preferredSize && VALID_DESKTOP_WIDGET_SIZES.has(preferredSize)
    ? preferredSize
    : starterDesktopWidgetSizeFor(widgetId);
  const id = nextInstanceId(settings.widgets, widgetId);
  const siblings = siblingRects(settings, null, monitorKey, monitors);
  const desired = { ...nextFreePlacement(siblings, size, canvasWidth, canvasHeight), ...desktopWidgetDimensions(size) };
  const arranged = arrangeDesktopRect(desired, siblings, { width: canvasWidth, height: canvasHeight });
  const pos = arranged.rejected ? desired : arranged.rect;
  const item: DesktopWidgetItem = {
    id,
    ...(id !== widgetId ? { widgetId } : {}),
    ...(pluginId ? { pluginId } : {}),
    size,
    x: pos.x,
    y: pos.y,
    ...(monitorKey ? { monitorKey } : {}),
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
  monitors: MonitorList = [],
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
  return addDesktopWidgetInstance(settings, widgetId, undefined, canvasWidth, canvasHeight, pluginId, settings.monitorKey, monitors);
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
  monitors: MonitorList = [],
): DesktopWidgetsSettings {
  const usable = supportedSizes.filter((size) => VALID_DESKTOP_WIDGET_SIZES.has(size));
  if (usable.length <= 1) return settings;
  return {
    ...settings,
    widgets: settings.widgets.map((item) => {
      if (item.id !== instanceId) return item;
      const index = usable.indexOf(item.size);
      const nextSize = usable[(index + 1) % usable.length] ?? item.size;
      const { width: _w, height: _h, ...rest } = item;
      const clamped = clampDesktopWidgetPosition(item.x, item.y, nextSize, canvasWidth, canvasHeight);
      const others = siblingRects(settings, item.id, item.monitorKey, monitors);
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
