import {
  DESKTOP_CANVAS_MARGIN,
  MAX_DESKTOP_HEIGHT,
  MAX_DESKTOP_WIDTH,
  MIN_DESKTOP_HEIGHT,
  MIN_DESKTOP_WIDTH,
  type DesktopAnchor,
  type DesktopLayoutPreset,
  type DesktopWidgetItem,
  type DesktopWidgetsSettings,
  type HostDisplayRecord,
  type RelativePresetItem,
} from "./types.ts";
import {
  clampDesktopDimension,
  clampDesktopWidgetPosition,
  desktopWidgetDimensions,
  findFreePlacement,
  widgetIdOf,
} from "./model.ts";

function clamp01(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.min(1, Number(value.toFixed(4))));
}

function nearestAnchor(cx: number, cy: number): DesktopAnchor {
  if (Math.abs(cx - 0.5) <= 0.16 && Math.abs(cy - 0.5) <= 0.16) return "center";
  const right = cx >= 0.5;
  const bottom = cy >= 0.5;
  if (!right && !bottom) return "top-left";
  if (right && !bottom) return "top-right";
  if (!right && bottom) return "bottom-left";
  return "bottom-right";
}

function displayFor(
  monitorKey: string | null | undefined,
  fallbackKey: string | null,
  displays: readonly HostDisplayRecord[],
): { index: number; width: number; height: number; monitorKey: string | null } {
  if (displays.length === 0) {
    return { index: 0, width: 1280, height: 800, monitorKey: monitorKey ?? fallbackKey ?? null };
  }
  const wanted = monitorKey ?? fallbackKey;
  let idx = wanted ? displays.findIndex((d) => d.monitorKey === wanted) : -1;
  if (idx < 0) idx = displays.findIndex((d) => d.primary);
  if (idx < 0) idx = 0;
  const found = displays[idx];
  return {
    index: idx,
    width: found.logicalWorkWidth > 0 ? found.logicalWorkWidth : 1280,
    height: found.logicalWorkHeight > 0 ? found.logicalWorkHeight : 800,
    monitorKey: found.monitorKey,
  };
}

export function captureLayoutPreset(
  id: string,
  name: string,
  settings: DesktopWidgetsSettings,
  displays: readonly HostDisplayRecord[],
  nowMs: number,
): DesktopLayoutPreset {
  const items: RelativePresetItem[] = settings.widgets
    .filter((item) => item.hidden !== true)
    .map((item) => {
      const disp = displayFor(item.monitorKey, settings.monitorKey, displays);
      const dims = desktopWidgetDimensions(item.size, item);
      const freeW = Math.max(1, disp.width - dims.width);
      const freeH = Math.max(1, disp.height - dims.height);
      const rx = clamp01(item.x / freeW);
      const ry = clamp01(item.y / freeH);
      const cx = (item.x + dims.width / 2) / Math.max(1, disp.width);
      const cy = (item.y + dims.height / 2) / Math.max(1, disp.height);
      return {
        widgetId: widgetIdOf(item),
        ...(item.pluginId ? { pluginId: item.pluginId } : {}),
        size: item.size,
        anchor: nearestAnchor(cx, cy),
        rx,
        ry,
        ...(item.width !== undefined ? { rw: clamp01(dims.width / disp.width) } : {}),
        ...(item.height !== undefined ? { rh: clamp01(dims.height / disp.height) } : {}),
        displayIndex: disp.index,
        ...(item.appearance ? { appearance: item.appearance } : {}),
        ...(item.config ? { config: { ...item.config } } : {}),
      };
    });

  return {
    id,
    name: name.trim() || id,
    createdAt: nowMs,
    opacity: settings.opacity,
    items,
  };
}

export function applyLayoutPreset(
  preset: DesktopLayoutPreset,
  current: DesktopWidgetsSettings,
  displays: readonly HostDisplayRecord[],
  availablePlugins?: ReadonlySet<string>,
): { settings: DesktopWidgetsSettings; applied: number; missing: string[] } {
  const nextWidgets: DesktopWidgetItem[] = [];
  const missing: string[] = [];
  const takenIds = new Set<string>();

  for (const entry of preset.items) {
    if (entry.pluginId && availablePlugins && !availablePlugins.has(entry.pluginId)) {
      if (!missing.includes(entry.pluginId)) missing.push(entry.pluginId);
      continue;
    }
    const targetDisp = displays.length > 0
      ? (displays[Math.min(entry.displayIndex, displays.length - 1)] ?? displays[0])
      : null;
    const canvasW = targetDisp && targetDisp.logicalWorkWidth > 0 ? targetDisp.logicalWorkWidth : 1280;
    const canvasH = targetDisp && targetDisp.logicalWorkHeight > 0 ? targetDisp.logicalWorkHeight : 800;
    const monitorKey = targetDisp ? targetDisp.monitorKey : current.monitorKey;

    const customDims = {
      ...(entry.rw !== undefined
        ? { width: clampDesktopDimension(entry.rw * canvasW, MIN_DESKTOP_WIDTH, MAX_DESKTOP_WIDTH) }
        : {}),
      ...(entry.rh !== undefined
        ? { height: clampDesktopDimension(entry.rh * canvasH, MIN_DESKTOP_HEIGHT, MAX_DESKTOP_HEIGHT) }
        : {}),
    };
    const dims = desktopWidgetDimensions(entry.size, customDims);
    const rawX = Math.max(DESKTOP_CANVAS_MARGIN, entry.rx * Math.max(1, canvasW - dims.width));
    const rawY = Math.max(DESKTOP_CANVAS_MARGIN, entry.ry * Math.max(1, canvasH - dims.height));
    const clamped = clampDesktopWidgetPosition(rawX, rawY, entry.size, canvasW, canvasH, customDims);
    const siblings = nextWidgets
      .filter((w) => (w.monitorKey ?? current.monitorKey) === monitorKey)
      .map((w) => ({ x: w.x, y: w.y, ...desktopWidgetDimensions(w.size, w) }));
    const placed = findFreePlacement(clamped.x, clamped.y, dims.width, dims.height, siblings, canvasW, canvasH)
      ?? { ...clamped, ...dims };

    let id = entry.widgetId;
    if (takenIds.has(id)) {
      let seq = 2;
      while (takenIds.has(`${entry.widgetId}#${seq}`)) seq += 1;
      id = `${entry.widgetId}#${seq}`;
    }
    takenIds.add(id);

    nextWidgets.push({
      id,
      ...(id !== entry.widgetId ? { widgetId: entry.widgetId } : {}),
      ...(entry.pluginId ? { pluginId: entry.pluginId } : {}),
      size: entry.size,
      x: placed.x,
      y: placed.y,
      ...(customDims.width !== undefined ? { width: customDims.width } : {}),
      ...(customDims.height !== undefined ? { height: customDims.height } : {}),
      ...(monitorKey ? { monitorKey } : {}),
      ...(entry.appearance ? { appearance: entry.appearance } : {}),
      ...(entry.config ? { config: { ...entry.config } } : {}),
    });
  }

  return {
    settings: {
      ...current,
      opacity: preset.opacity,
      widgets: nextWidgets,
    },
    applied: nextWidgets.length,
    missing,
  };
}
