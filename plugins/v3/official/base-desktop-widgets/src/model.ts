import {
  DEFAULT_DESKTOP_OPACITY,
  DESKTOP_CANVAS_MARGIN,
  DESKTOP_CARD_GAP,
  DESKTOP_GRID_STEP,
  MAX_DESKTOP_HEIGHT,
  MAX_DESKTOP_OPACITY,
  MAX_DESKTOP_WIDTH,
  MIN_DESKTOP_HEIGHT,
  MIN_DESKTOP_OPACITY,
  MIN_DESKTOP_WIDTH,
  STARTER_WIDGET_CATALOG,
  type DesktopWidgetAppearance,
  type DesktopWidgetImageBackground,
  type DesktopWidgetImageFit,
  type DesktopWidgetImageOrder,
  type DesktopWidgetItem,
  type DesktopWidgetMaterial,
  type DesktopWidgetStylePreset,
  type DesktopWidgetRect,
  type DesktopWidgetSize,
  type DesktopWidgetsSettings,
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

const PRESET_MATERIALS: Readonly<Record<DesktopWidgetStylePreset, DesktopWidgetMaterial>> = {
  "ios-solid": "solid",
  "ios-glass": "liquid-glass",
};
const VALID_MATERIALS = new Set<DesktopWidgetMaterial>(["solid", "liquid-glass", "image", "frameless"]);
const VALID_FITS = new Set<DesktopWidgetImageFit>(["cover", "contain", "fill"]);
const VALID_ORDERS = new Set<DesktopWidgetImageOrder>(["sequential", "shuffle"]);
const UTF8_ENCODER = new TextEncoder();

export function utf8ByteLength(value: string): number {
  return UTF8_ENCODER.encode(value).length;
}

export function measureWidgetConfigBytes(config: Record<string, unknown>): number {
  return utf8ByteLength(JSON.stringify(config));
}

export function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function clampDesktopOpacity(value: number): number {
  if (!Number.isFinite(value)) return DEFAULT_DESKTOP_OPACITY;
  return Math.max(MIN_DESKTOP_OPACITY, Math.min(MAX_DESKTOP_OPACITY, Math.round(value)));
}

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
  const safeW = Number.isFinite(canvasWidth) && canvasWidth > 0 ? canvasWidth : 1280;
  const safeH = Number.isFinite(canvasHeight) && canvasHeight > 0 ? canvasHeight : 800;
  const maxX = Math.max(DESKTOP_CANVAS_MARGIN, Math.floor((safeW - width - DESKTOP_CANVAS_MARGIN) / DESKTOP_GRID_STEP) * DESKTOP_GRID_STEP);
  const maxY = Math.max(DESKTOP_CANVAS_MARGIN, Math.floor((safeH - height - DESKTOP_CANVAS_MARGIN) / DESKTOP_GRID_STEP) * DESKTOP_GRID_STEP);
  return {
    x: Math.max(DESKTOP_CANVAS_MARGIN, Math.min(maxX, snapToDesktopGrid(x))),
    y: Math.max(DESKTOP_CANVAS_MARGIN, Math.min(maxY, snapToDesktopGrid(y))),
  };
}

export function starterSizeFor(id: string): DesktopWidgetSize {
  return STARTER_WIDGET_CATALOG.find((item) => item.id === id)?.defaultSize ?? "m";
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

export function normalizeImageBackground(raw: unknown): DesktopWidgetImageBackground | null {
  if (!isPlainObject(raw)) return null;
  const grantId = typeof raw.grantId === "string" && /^[0-9a-f]{16}$/.test(raw.grantId) ? raw.grantId : "";
  if (!grantId) return null;
  const mode = raw.mode === "folder" ? "folder" : "file";
  const label = typeof raw.label === "string" ? raw.label.trim() : "";
  const fit = typeof raw.fit === "string" && VALID_FITS.has(raw.fit as DesktopWidgetImageFit) ? (raw.fit as DesktopWidgetImageFit) : "cover";
  const order = typeof raw.order === "string" && VALID_ORDERS.has(raw.order as DesktopWidgetImageOrder) ? (raw.order as DesktopWidgetImageOrder) : "sequential";
  const intervalRaw = typeof raw.intervalSec === "number" && Number.isFinite(raw.intervalSec) ? Math.round(raw.intervalSec) : 300;
  const scrimRaw = typeof raw.scrim === "number" && Number.isFinite(raw.scrim) ? Math.round(raw.scrim) : 28;
  const blurRaw = typeof raw.blur === "number" && Number.isFinite(raw.blur) ? Math.round(raw.blur) : 0;
  return {
    grantId,
    mode,
    label,
    fit,
    intervalSec: Math.max(10, Math.min(86_400, intervalRaw)),
    order,
    scrim: Math.max(0, Math.min(80, scrimRaw)),
    blur: Math.max(0, Math.min(24, blurRaw)),
  };
}

export function normalizeAppearance(raw: unknown): DesktopWidgetAppearance | undefined {
  if (!isPlainObject(raw)) return undefined;
  const out: DesktopWidgetAppearance = {};
  if (typeof raw.material === "string" && VALID_MATERIALS.has(raw.material as DesktopWidgetMaterial)) {
    out.material = raw.material as DesktopWidgetMaterial;
  }
  if ((raw.preset === "ios-solid" || raw.preset === "ios-glass") && PRESET_MATERIALS[raw.preset] === out.material) {
    out.preset = raw.preset;
  }
  if (typeof raw.opacity === "number" && Number.isFinite(raw.opacity)) {
    out.opacity = clampDesktopOpacity(raw.opacity);
  }
  if (typeof raw.blur === "number" && Number.isFinite(raw.blur)) {
    out.blur = Math.max(0, Math.min(48, Math.round(raw.blur)));
  }
  if (raw.image !== undefined) {
    const img = normalizeImageBackground(raw.image);
    if (img) out.image = img;
  }
  return Object.keys(out).length > 0 ? out : undefined;
}

export function normalizeWidgetConfig(raw: unknown): Record<string, unknown> | undefined {
  if (!isPlainObject(raw)) return undefined;
  const entries = Object.entries(raw).filter(([, value]) => value !== undefined);
  return entries.length > 0 ? Object.fromEntries(entries) : undefined;
}

export function normalizeDesktopWidgetsSettings(raw: unknown): DesktopWidgetsSettings {
  if (!isPlainObject(raw)) {
    return { enabled: false, monitorKey: null, locked: false, opacity: DEFAULT_DESKTOP_OPACITY, widgets: defaultDesktopWidgetItems() };
  }
  const enabled = raw.enabled === true;
  const monitorKey = typeof raw.monitorKey === "string" && raw.monitorKey.trim() !== "" ? raw.monitorKey.trim() : null;
  const locked = raw.locked === true;
  const opacity = typeof raw.opacity === "number" ? clampDesktopOpacity(raw.opacity) : DEFAULT_DESKTOP_OPACITY;
  const seen = new Set<string>();
  const widgets: DesktopWidgetItem[] = [];
  if (Array.isArray(raw.widgets)) {
    for (const entry of raw.widgets) {
      if (!isPlainObject(entry)) continue;
      const id = typeof entry.id === "string" ? entry.id.trim() : "";
      if (!id || seen.has(id)) continue;
      seen.add(id);
      const widgetId = typeof entry.widgetId === "string" && entry.widgetId.trim() !== "" && entry.widgetId.trim() !== id ? entry.widgetId.trim() : undefined;
      const pluginId = typeof entry.pluginId === "string" && entry.pluginId.trim() !== "" ? entry.pluginId.trim() : undefined;
      const size = typeof entry.size === "string" && VALID_DESKTOP_WIDGET_SIZES.has(entry.size as DesktopWidgetSize)
        ? (entry.size as DesktopWidgetSize)
        : starterSizeFor(widgetId ?? id);
      const x = typeof entry.x === "number" && Number.isFinite(entry.x) ? Math.max(0, snapToDesktopGrid(entry.x)) : DESKTOP_CANVAS_MARGIN;
      const y = typeof entry.y === "number" && Number.isFinite(entry.y) ? Math.max(0, snapToDesktopGrid(entry.y)) : DESKTOP_CANVAS_MARGIN;
      const width = typeof entry.width === "number" && Number.isFinite(entry.width) ? clampDesktopDimension(entry.width, MIN_DESKTOP_WIDTH, MAX_DESKTOP_WIDTH) : undefined;
      const height = typeof entry.height === "number" && Number.isFinite(entry.height) ? clampDesktopDimension(entry.height, MIN_DESKTOP_HEIGHT, MAX_DESKTOP_HEIGHT) : undefined;
      const itemMonitorKey = typeof entry.monitorKey === "string" && entry.monitorKey.trim() !== "" ? entry.monitorKey.trim() : undefined;
      const appearance = normalizeAppearance(entry.appearance);
      const config = normalizeWidgetConfig(entry.config);
      widgets.push({
        id,
        ...(widgetId ? { widgetId } : {}),
        ...(pluginId ? { pluginId } : {}),
        size,
        x,
        y,
        ...(width !== undefined ? { width } : {}),
        ...(height !== undefined ? { height } : {}),
        ...(itemMonitorKey ? { monitorKey: itemMonitorKey } : {}),
        ...(appearance ? { appearance } : {}),
        ...(config ? { config } : {}),
        ...(entry.hidden === true ? { hidden: true } : {}),
        ...(entry.fresh === true ? { fresh: true as const } : {}),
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

export function desktopRectsCollide(a: DesktopWidgetRect, b: DesktopWidgetRect, gap = 0): boolean {
  const eps = 0.5;
  return a.x < b.x + b.width + gap - eps
    && b.x < a.x + a.width + gap - eps
    && a.y < b.y + b.height + gap - eps
    && b.y < a.y + a.height + gap - eps;
}

export function findFreePlacement(
  desiredX: number,
  desiredY: number,
  width: number,
  height: number,
  others: readonly DesktopWidgetRect[],
  canvasWidth = 1280,
  canvasHeight = 800,
): DesktopWidgetRect | null {
  if (width + DESKTOP_CANVAS_MARGIN * 2 > canvasWidth || height + DESKTOP_CANVAS_MARGIN * 2 > canvasHeight) {
    return null;
  }
  const maxX = Math.max(DESKTOP_CANVAS_MARGIN, Math.floor((canvasWidth - width - DESKTOP_CANVAS_MARGIN) / DESKTOP_GRID_STEP) * DESKTOP_GRID_STEP);
  const maxY = Math.max(DESKTOP_CANVAS_MARGIN, Math.floor((canvasHeight - height - DESKTOP_CANVAS_MARGIN) / DESKTOP_GRID_STEP) * DESKTOP_GRID_STEP);
  const startX = Math.max(DESKTOP_CANVAS_MARGIN, Math.min(maxX, snapToDesktopGrid(desiredX)));
  const startY = Math.max(DESKTOP_CANVAS_MARGIN, Math.min(maxY, snapToDesktopGrid(desiredY)));
  const landing = { x: startX, y: startY, width, height };
  if (!others.some((other) => desktopRectsCollide(landing, other, DESKTOP_CARD_GAP))) return landing;
  for (const spacing of [DESKTOP_CARD_GAP, 0]) {
    let best: { rect: DesktopWidgetRect; dist: number } | null = null;
    for (let y = DESKTOP_CANVAS_MARGIN; y <= maxY; y += DESKTOP_GRID_STEP) {
      for (let x = DESKTOP_CANVAS_MARGIN; x <= maxX; x += DESKTOP_GRID_STEP) {
        const candidate = { x, y, width, height };
        if (others.some((other) => desktopRectsCollide(candidate, other, spacing))) continue;
        const dist = (x - startX) ** 2 + (y - startY) ** 2;
        if (!best || dist < best.dist) best = { rect: candidate, dist };
      }
    }
    if (best) return best.rect;
  }
  return null;
}

export function toggleDesktopWidgetItem(
  settings: DesktopWidgetsSettings,
  widgetId: string,
  enabled: boolean,
  pluginId?: string,
  canvasWidth = 1280,
  canvasHeight = 800,
): DesktopWidgetsSettings {
  if (!enabled) {
    return {
      ...settings,
      widgets: settings.widgets.filter((item) => item.id !== widgetId && widgetIdOf(item) !== widgetId),
    };
  }
  if (settings.widgets.some((item) => item.id === widgetId || widgetIdOf(item) === widgetId)) {
    return settings;
  }
  const size = starterSizeFor(widgetId);
  const dims = desktopWidgetDimensions(size);
  const desiredX = Math.max(DESKTOP_CANVAS_MARGIN, canvasWidth - dims.width - 32);
  const others = settings.widgets
    .filter((item) => item.hidden !== true)
    .map((item) => ({ x: item.x, y: item.y, ...desktopWidgetDimensions(item.size, item) }));
  const placed = findFreePlacement(desiredX, 32, dims.width, dims.height, others, canvasWidth, canvasHeight)
    ?? { x: DESKTOP_CANVAS_MARGIN, y: DESKTOP_CANVAS_MARGIN, ...dims };
  return {
    ...settings,
    widgets: [
      ...settings.widgets,
      {
        id: widgetId,
        ...(pluginId ? { pluginId } : {}),
        size,
        x: placed.x,
        y: placed.y,
        ...(settings.monitorKey ? { monitorKey: settings.monitorKey } : {}),
      },
    ],
  };
}
