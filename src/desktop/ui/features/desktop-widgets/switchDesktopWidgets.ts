import { listDesktopWidgetMonitors } from "./api";
import { placeStarterWidgets } from "./layout";
import type { useDesktopWidgetsSettings } from "./storage";
import type { DesktopMonitorInfo } from "./types";

type SaveDesktopWidgets = ReturnType<typeof useDesktopWidgetsSettings>["save"];

export async function switchDesktopWidgets(save: SaveDesktopWidgets, enabled: boolean, known: DesktopMonitorInfo[] = []) {
  const next = save((current) => ({ ...current, enabled }));
  if (!enabled) return next;
  const monitors = await listDesktopWidgetMonitors().catch(() => known);
  return save((current) => (current.enabled ? placeStarterWidgets(current, monitors) : current));
}
