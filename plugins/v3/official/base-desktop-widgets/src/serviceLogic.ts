import {
  BASE_PLUGIN_ID,
  BUILTIN_DESKTOP_WIDGETS_OWNER,
  BUILTIN_WIDGET_IDS,
  type DesktopWidgetItem,
  type DesktopWidgetsSettings,
  type HostDisplayRecord,
  type PublicDesktopDisplay,
  type PublicDesktopWidgetInstance,
} from "./types.ts";
import {
  desktopWidgetDimensions,
  parseDesktopWidgetsSettings,
  widgetIdOf,
} from "./model.ts";

export type InstanceDiffEvent =
  | {
      type: "instanceAdded";
      ownerPlugin: string;
      payload: {
        instanceId: string;
        widgetId: string;
        ownerPlugin: string;
        instance: PublicDesktopWidgetInstance;
      };
    }
  | {
      type: "instanceRemoved";
      ownerPlugin: string;
      payload: { instanceId: string; widgetId: string; ownerPlugin: string };
    }
  | {
      type: "instanceChanged";
      ownerPlugin: string;
      payload: {
        instanceId: string;
        instance: PublicDesktopWidgetInstance;
        change: "bounds" | "display" | "config" | "visibility";
      };
    };

export function logicError(code: string, message: string, data?: Record<string, unknown>): Error {
  return Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
}

export function toPublicDisplays(displays: readonly HostDisplayRecord[]): PublicDesktopDisplay[] {
  return displays.map((d) => ({
    id: d.id,
    name: d.name ?? null,
    primary: Boolean(d.primary),
    bounds: { ...d.bounds },
    workArea: { ...d.workArea },
    scaleFactor: d.scaleFactor,
  }));
}

export function resolveDisplayByMonitorKey(
  itemMonitorKey: string | null | undefined,
  fallbackMonitorKey: string | null,
  displays: readonly HostDisplayRecord[],
): { displayId: string; monitorKey: string | null; canvasWidth: number; canvasHeight: number } {
  const preferred = itemMonitorKey ?? fallbackMonitorKey;
  if (displays.length === 0) {
    return { displayId: preferred ?? "primary", monitorKey: preferred ?? null, canvasWidth: 1280, canvasHeight: 800 };
  }
  const found =
    (preferred ? displays.find((d) => d.monitorKey === preferred) : undefined) ??
    displays.find((d) => d.primary) ??
    displays[0];
  return {
    displayId: found.id,
    monitorKey: found.monitorKey,
    canvasWidth: found.logicalWorkWidth > 0 ? found.logicalWorkWidth : 1280,
    canvasHeight: found.logicalWorkHeight > 0 ? found.logicalWorkHeight : 800,
  };
}

export function resolveRequestedDisplay(
  requestedDisplayId: string | undefined,
  fallbackMonitorKey: string | null,
  displays: readonly HostDisplayRecord[],
  maskDisplayId?: (rawDisplayId: string) => string,
): { displayId: string; monitorKey: string | null; canvasWidth: number; canvasHeight: number } {
  if (requestedDisplayId === undefined) {
    return resolveDisplayByMonitorKey(undefined, fallbackMonitorKey, displays);
  }
  const trimmed = requestedDisplayId.trim();
  if (!trimmed) throw logicError("bad-params", "display must be a non-empty display id");
  if (displays.length === 0) {
    if (trimmed === "primary") {
      return { displayId: "primary", monitorKey: fallbackMonitorKey, canvasWidth: 1280, canvasHeight: 800 };
    }
    throw logicError("bad-params", `unknown display "${trimmed}"`, { display: trimmed });
  }
  const found = displays.find((d) => d.id === trimmed || (maskDisplayId !== undefined && maskDisplayId(d.id) === trimmed));
  if (!found) throw logicError("bad-params", `unknown display "${trimmed}"`, { display: trimmed });
  return {
    displayId: found.id,
    monitorKey: found.monitorKey,
    canvasWidth: found.logicalWorkWidth > 0 ? found.logicalWorkWidth : 1280,
    canvasHeight: found.logicalWorkHeight > 0 ? found.logicalWorkHeight : 800,
  };
}

export function ownerPluginOfItem(
  item: Pick<DesktopWidgetItem, "id" | "widgetId" | "pluginId">,
  knownPluginIds: readonly string[] = [],
  ownedWidgetsByPlugin?: ReadonlyMap<string, ReadonlySet<string>>,
): string {
  if (item.pluginId && item.pluginId.trim() !== "") return item.pluginId.trim();
  const wid = widgetIdOf(item);
  if (wid === "weather" && knownPluginIds.includes("@fuyu/weather")) return "@fuyu/weather";
  if (BUILTIN_WIDGET_IDS.has(wid)) return BUILTIN_DESKTOP_WIDGETS_OWNER;
  const candidates = new Set<string>();
  if (ownedWidgetsByPlugin) {
    for (const [pluginId, widgetIds] of ownedWidgetsByPlugin.entries()) {
      if (pluginId !== BUILTIN_DESKTOP_WIDGETS_OWNER && widgetIds.has(wid)) {
        candidates.add(pluginId);
      }
    }
  }
  if (candidates.size === 1) {
    for (const sole of candidates) return sole;
  }
  return BUILTIN_DESKTOP_WIDGETS_OWNER;
}

export function isWidgetOwnedByCaller(input: {
  widgetId: string;
  callerPlugin: string;
  canPlaceDesktopWidgets: boolean;
  ownedWidgetIds: ReadonlySet<string> | null;
}): boolean {
  if (!input.canPlaceDesktopWidgets) return false;
  if (input.callerPlugin === BUILTIN_DESKTOP_WIDGETS_OWNER || input.callerPlugin === BASE_PLUGIN_ID) return true;
  if (input.callerPlugin === "@fuyu/weather" && input.widgetId === "weather") return true;
  if (BUILTIN_WIDGET_IDS.has(input.widgetId)) {
    return input.callerPlugin.startsWith("@fuyu/") && Boolean(input.ownedWidgetIds?.has(input.widgetId));
  }
  if (!input.ownedWidgetIds) return false;
  return input.ownedWidgetIds.has(input.widgetId);
}

export function toPublicInstance(
  item: DesktopWidgetItem,
  settings: DesktopWidgetsSettings,
  displays: readonly HostDisplayRecord[],
  knownPluginIds: readonly string[] = [],
  ownedWidgetsByPlugin?: ReadonlyMap<string, ReadonlySet<string>>,
): PublicDesktopWidgetInstance {
  const resolved = resolveDisplayByMonitorKey(item.monitorKey, settings.monitorKey, displays);
  const dims = desktopWidgetDimensions(item.size, item);
  return {
    instanceId: item.id,
    widgetId: widgetIdOf(item),
    ownerPlugin: ownerPluginOfItem(item, knownPluginIds, ownedWidgetsByPlugin),
    display: resolved.displayId,
    size: item.size,
    bounds: { x: item.x, y: item.y, width: dims.width, height: dims.height },
    chrome: item.appearance?.material === "frameless" ? "frameless" : "glass",
    locked: settings.locked,
    hidden: item.hidden === true,
    config: (item.config ? { ...item.config } : {}) as PublicDesktopWidgetInstance["config"],
  };
}

export function listPublicInstances(
  raw: string | null | undefined,
  displays: readonly HostDisplayRecord[],
  knownPluginIds: readonly string[] = [],
  ownedWidgetsByPlugin?: ReadonlyMap<string, ReadonlySet<string>>,
): PublicDesktopWidgetInstance[] {
  if (raw === null || raw === undefined || raw.trim() === "") return [];
  const settings = parseDesktopWidgetsSettings(raw);
  return settings.widgets.map((item) => toPublicInstance(item, settings, displays, knownPluginIds, ownedWidgetsByPlugin));
}

export function diffDesktopWidgetInstances(
  before: readonly PublicDesktopWidgetInstance[],
  after: readonly PublicDesktopWidgetInstance[],
): InstanceDiffEvent[] {
  const prevById = new Map(before.map((item) => [item.instanceId, item]));
  const nextById = new Map(after.map((item) => [item.instanceId, item]));
  const events: InstanceDiffEvent[] = [];

  for (const prev of before) {
    if (!nextById.has(prev.instanceId)) {
      events.push({
        type: "instanceRemoved",
        ownerPlugin: prev.ownerPlugin,
        payload: { instanceId: prev.instanceId, widgetId: prev.widgetId, ownerPlugin: prev.ownerPlugin },
      });
    }
  }
  for (const next of after) {
    const prev = prevById.get(next.instanceId);
    if (!prev) {
      events.push({
        type: "instanceAdded",
        ownerPlugin: next.ownerPlugin,
        payload: { instanceId: next.instanceId, widgetId: next.widgetId, ownerPlugin: next.ownerPlugin, instance: next },
      });
      continue;
    }
    const changes: ("bounds" | "display" | "config" | "visibility")[] = [];
    if (prev.display !== next.display) changes.push("display");
    if (
      prev.bounds.x !== next.bounds.x ||
      prev.bounds.y !== next.bounds.y ||
      prev.bounds.width !== next.bounds.width ||
      prev.bounds.height !== next.bounds.height
    ) {
      changes.push("bounds");
    }
    if (JSON.stringify(prev.config) !== JSON.stringify(next.config)) changes.push("config");
    if (prev.hidden !== next.hidden) changes.push("visibility");
    for (const change of changes) {
      events.push({
        type: "instanceChanged",
        ownerPlugin: next.ownerPlugin,
        payload: { instanceId: next.instanceId, instance: next, change },
      });
    }
  }
  return events;
}
