import {
  STARTER_DESKTOP_WIDGETS,
  type DesktopMonitorInfo,
  type DesktopWidgetItem,
  type DesktopWidgetSize,
  type DesktopWidgetsSettings,
} from "./types.ts";

export const DESKTOP_GRID_STEP = 16;
export const DESKTOP_CANVAS_MARGIN = 16;
export const DESKTOP_CARD_GAP = 16;
export const MIN_DESKTOP_OPACITY = 40;
export const MAX_DESKTOP_OPACITY = 100;
export const DEFAULT_DESKTOP_OPACITY = 84;

export const DESKTOP_WIDGET_BOX: Readonly<Record<DesktopWidgetSize, { width: number; height: number }>> = {
  s: { width: 208, height: 144 },
  m: { width: 320, height: 176 },
  l: { width: 320, height: 272 },
};

const VALID_SIZES = new Set<DesktopWidgetSize>(["s", "m", "l"]);

export function snapToDesktopGrid(value: number): number {
  if (!Number.isFinite(value)) return DESKTOP_CANVAS_MARGIN;
  return Math.round(value / DESKTOP_GRID_STEP) * DESKTOP_GRID_STEP;
}

export function clampDesktopOpacity(value: number): number {
  if (!Number.isFinite(value)) return DEFAULT_DESKTOP_OPACITY;
  return Math.max(MIN_DESKTOP_OPACITY, Math.min(MAX_DESKTOP_OPACITY, Math.round(value)));
}

export function desktopWidgetDimensions(size: DesktopWidgetSize): { width: number; height: number } {
  return DESKTOP_WIDGET_BOX[size] ?? DESKTOP_WIDGET_BOX.m;
}

export function clampDesktopWidgetPosition(
  x: number,
  y: number,
  size: DesktopWidgetSize,
  canvasWidth: number,
  canvasHeight: number,
): { x: number; y: number } {
  const { width, height } = desktopWidgetDimensions(size);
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
      const size = normalizeSize(item.size, id);
      const x = typeof item.x === "number" && Number.isFinite(item.x) ? snapToDesktopGrid(item.x) : DESKTOP_CANVAS_MARGIN;
      const y = typeof item.y === "number" && Number.isFinite(item.y) ? snapToDesktopGrid(item.y) : DESKTOP_CANVAS_MARGIN;
      const itemMonitorKey = typeof item.monitorKey === "string" && item.monitorKey.trim() !== ""
        ? item.monitorKey.trim()
        : undefined;
      widgets.push(
        itemMonitorKey
          ? { id, size, x: Math.max(0, x), y: Math.max(0, y), monitorKey: itemMonitorKey }
          : { id, size, x: Math.max(0, x), y: Math.max(0, y) },
      );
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
    const box = desktopWidgetDimensions(item.size);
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

export function toggleDesktopWidget(
  settings: DesktopWidgetsSettings,
  widgetId: string,
  enabled: boolean,
  canvasWidth = 1280,
  canvasHeight = 800,
): DesktopWidgetsSettings {
  const exists = settings.widgets.some((item) => item.id === widgetId);
  if (!enabled) {
    if (!exists) return settings;
    return { ...settings, widgets: settings.widgets.filter((item) => item.id !== widgetId) };
  }
  if (exists) return settings;
  const size = starterSizeFor(widgetId);
  const pos = nextFreePlacement(settings.widgets, size, canvasWidth, canvasHeight);
  const item: DesktopWidgetItem = settings.monitorKey
    ? { id: widgetId, size, x: pos.x, y: pos.y, monitorKey: settings.monitorKey }
    : { id: widgetId, size, x: pos.x, y: pos.y };
  return {
    ...settings,
    widgets: [...settings.widgets, item],
  };
}

export function updateDesktopWidgetPosition(
  settings: DesktopWidgetsSettings,
  widgetId: string,
  x: number,
  y: number,
  canvasWidth: number,
  canvasHeight: number,
): DesktopWidgetsSettings {
  return {
    ...settings,
    widgets: settings.widgets.map((item) => {
      if (item.id !== widgetId) return item;
      const clamped = clampDesktopWidgetPosition(x, y, item.size, canvasWidth, canvasHeight);
      return { ...item, x: clamped.x, y: clamped.y };
    }),
  };
}

export function cycleDesktopWidgetSize(
  settings: DesktopWidgetsSettings,
  widgetId: string,
  supportedSizes: readonly DesktopWidgetSize[],
  canvasWidth = 1280,
  canvasHeight = 800,
): DesktopWidgetsSettings {
  const usable = supportedSizes.filter((size) => VALID_SIZES.has(size));
  if (usable.length <= 1) return settings;
  return {
    ...settings,
    widgets: settings.widgets.map((item) => {
      if (item.id !== widgetId) return item;
      const index = usable.indexOf(item.size);
      const nextSize = usable[(index + 1) % usable.length] ?? item.size;
      const clamped = clampDesktopWidgetPosition(item.x, item.y, nextSize, canvasWidth, canvasHeight);
      return { ...item, size: nextSize, x: clamped.x, y: clamped.y };
    }),
  };
}

export function resetDesktopWidgetLayout(
  settings: DesktopWidgetsSettings,
  canvasWidth = 1280,
  canvasHeight = 800,
): DesktopWidgetsSettings {
  const ids = settings.widgets.length > 0 ? settings.widgets.map((item) => item.id) : ["todos", "system-status"];
  let next: DesktopWidgetsSettings = { ...settings, widgets: [] };
  for (const id of ids) {
    next = toggleDesktopWidget(next, id, true, canvasWidth, canvasHeight);
  }
  return next;
}

export function resolveWidgetMonitorKey(
  item: Pick<DesktopWidgetItem, "monitorKey">,
  fallbackMonitorKey: string | null,
  monitors: readonly Pick<DesktopMonitorInfo, "key" | "isPrimary">[],
): string | null {
  const preferred = item.monitorKey ?? fallbackMonitorKey;
  if (monitors.length === 0) return preferred;
  const connected = new Set(monitors.map((monitor) => monitor.key));
  if (preferred && connected.has(preferred)) return preferred;
  return monitors.find((monitor) => monitor.isPrimary)?.key ?? monitors[0].key;
}

export function widgetsForMonitor(
  settings: DesktopWidgetsSettings,
  canvasMonitorKey: string | null,
  monitors: readonly Pick<DesktopMonitorInfo, "key" | "isPrimary">[],
): DesktopWidgetItem[] {
  if (!canvasMonitorKey) return settings.widgets;
  return settings.widgets.filter(
    (item) => resolveWidgetMonitorKey(item, settings.monitorKey, monitors) === canvasMonitorKey,
  );
}

export function requestedMonitorKeys(settings: DesktopWidgetsSettings): string[] {
  if (settings.widgets.length === 0) {
    return settings.monitorKey ? [settings.monitorKey] : [];
  }
  const seen = new Set<string>();
  const keys: string[] = [];
  for (const item of settings.widgets) {
    const key = item.monitorKey ?? settings.monitorKey ?? "";
    if (!seen.has(key)) {
      seen.add(key);
      keys.push(key);
    }
  }
  return keys;
}

export function setDesktopWidgetMonitor(
  settings: DesktopWidgetsSettings,
  widgetId: string,
  monitorKey: string | null,
  canvasWidth?: number,
  canvasHeight?: number,
): DesktopWidgetsSettings {
  return {
    ...settings,
    widgets: settings.widgets.map((item) => {
      if (item.id !== widgetId) return item;
      const clamped = canvasWidth && canvasHeight
        ? clampDesktopWidgetPosition(item.x, item.y, item.size, canvasWidth, canvasHeight)
        : { x: item.x, y: item.y };
      return monitorKey
        ? { ...item, x: clamped.x, y: clamped.y, monitorKey }
        : { id: item.id, size: item.size, x: clamped.x, y: clamped.y };
    }),
  };
}

export function nextMonitorKey(
  currentKey: string | null,
  monitors: readonly Pick<DesktopMonitorInfo, "key">[],
): string | null {
  if (monitors.length === 0) return null;
  const index = currentKey ? monitors.findIndex((monitor) => monitor.key === currentKey) : -1;
  return monitors[(index + 1) % monitors.length]?.key ?? monitors[0].key;
}
