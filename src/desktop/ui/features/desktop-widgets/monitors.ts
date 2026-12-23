import { clampDesktopWidgetPosition } from "./model.ts";
import { matchMonitorKey } from "./monitorMatch.ts";
import type { DesktopMonitorInfo, DesktopWidgetItem, DesktopWidgetsSettings } from "./types.ts";

export function resolveWidgetMonitorKey(
  item: Pick<DesktopWidgetItem, "monitorKey">,
  fallbackMonitorKey: string | null,
  monitors: readonly Pick<DesktopMonitorInfo, "key" | "isPrimary">[],
): string | null {
  const preferred = item.monitorKey ?? fallbackMonitorKey;
  if (monitors.length === 0) return preferred;
  const matched = matchMonitorKey(preferred, monitors.map((monitor) => monitor.key));
  if (matched) return matched;
  return monitors.find((monitor) => monitor.isPrimary)?.key ?? monitors[0].key;
}

export type DesktopMonitorPlace = Pick<DesktopMonitorInfo, "key" | "isPrimary"> & Partial<Pick<DesktopMonitorInfo, "workWidth" | "workHeight">>;

export function monitorCanvas(
  monitorKey: string | null | undefined,
  fallbackMonitorKey: string | null,
  monitors: readonly DesktopMonitorPlace[],
): { width: number; height: number } | null {
  const key = resolveWidgetMonitorKey({ monitorKey: monitorKey ?? undefined }, fallbackMonitorKey, monitors);
  const monitor = monitors.find((candidate) => candidate.key === key);
  return monitor?.workWidth && monitor.workHeight ? { width: monitor.workWidth, height: monitor.workHeight } : null;
}

export function widgetsForMonitor(
  settings: DesktopWidgetsSettings,
  canvasMonitorKey: string | null,
  monitors: readonly Pick<DesktopMonitorInfo, "key" | "isPrimary">[],
): DesktopWidgetItem[] {
  const visible = settings.widgets.filter((item) => item.hidden !== true);
  if (!canvasMonitorKey) return visible;
  return visible.filter(
    (item) => resolveWidgetMonitorKey(item, settings.monitorKey, monitors) === canvasMonitorKey,
  );
}

export function isOnHomeMonitor(
  item: Pick<DesktopWidgetItem, "monitorKey">,
  fallbackMonitorKey: string | null,
  canvasMonitorKey: string | null,
  monitors: readonly Pick<DesktopMonitorInfo, "key">[],
): boolean {
  if (!canvasMonitorKey) return true;
  const preferred = item.monitorKey ?? fallbackMonitorKey;
  return (matchMonitorKey(preferred, monitors.map((monitor) => monitor.key)) ?? preferred) === canvasMonitorKey;
}

export function monitorKeyForCopy(
  item: Pick<DesktopWidgetItem, "monitorKey">,
  fallbackMonitorKey: string | null,
  canvasMonitorKey: string | null,
): string | null {
  return item.monitorKey ? canvasMonitorKey ?? item.monitorKey : fallbackMonitorKey;
}

export function requestedMonitorKeys(settings: DesktopWidgetsSettings): string[] {
  const visible = settings.widgets.filter((item) => item.hidden !== true);
  if (visible.length === 0) {
    return settings.monitorKey ? [settings.monitorKey] : [];
  }
  const seen = new Set<string>();
  const keys: string[] = [];
  for (const item of visible) {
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
  instanceId: string,
  monitorKey: string | null,
  canvasWidth?: number,
  canvasHeight?: number,
  position?: { x: number; y: number },
): DesktopWidgetsSettings {
  return {
    ...settings,
    widgets: settings.widgets.map((item) => {
      if (item.id !== instanceId) return item;
      const baseX = position ? position.x : item.x;
      const baseY = position ? position.y : item.y;
      const clamped = canvasWidth && canvasHeight
        ? clampDesktopWidgetPosition(baseX, baseY, item.size, canvasWidth, canvasHeight, item)
        : { x: baseX, y: baseY };
      if (monitorKey) {
        return { ...item, x: clamped.x, y: clamped.y, monitorKey };
      }
      const { monitorKey: _removed, ...rest } = item;
      return { ...rest, x: clamped.x, y: clamped.y };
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
