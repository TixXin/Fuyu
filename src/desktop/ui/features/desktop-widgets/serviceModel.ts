import {
  parseDesktopWidgetsSettings,
  desktopWidgetDimensions,
  widgetIdOf,
} from "./model.ts";
import {
  STARTER_DESKTOP_WIDGETS,
  type DesktopWidgetItem,
  type DesktopWidgetRect,
  type DesktopWidgetSize,
  type DesktopWidgetsSettings,
} from "./types.ts";

export const BUILTIN_DESKTOP_WIDGETS_OWNER = "desktop-widgets";
export const MAX_WIDGETS_PER_PLUGIN = 8;
const STARTER_IDS = new Set(STARTER_DESKTOP_WIDGETS.map((item) => item.id));

export type HostDisplayRecord = {
  id: string;
  monitorKey: string;
  name: string | null;
  primary: boolean;
  bounds: { x: number; y: number; width: number; height: number };
  workArea: { x: number; y: number; width: number; height: number };
  scaleFactor: number;
  logicalWorkWidth: number;
  logicalWorkHeight: number;
};

export type PublicDesktopDisplay = {
  id: string;
  name: string | null;
  primary: boolean;
  bounds: { x: number; y: number; width: number; height: number };
  workArea: { x: number; y: number; width: number; height: number };
  scaleFactor: number;
};

export type PublicDesktopWidgetInstance = {
  instanceId: string;
  widgetId: string;
  ownerPlugin: string;
  display: string;
  size: DesktopWidgetSize;
  bounds: DesktopWidgetRect;
  chrome: "glass" | "frameless";
  locked: boolean;
  hidden: boolean;
  config: Record<string, unknown>;
};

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

export type ResolvedDisplay = {
  displayId: string;
  monitorKey: string | null;
  canvasWidth: number;
  canvasHeight: number;
};

export function logicError(code: string, message: string, data?: Record<string, unknown>): Error {
  return Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
}

export function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function pluginShortName(pluginId: string): string {
  const slash = pluginId.indexOf("/");
  return slash >= 0 ? pluginId.slice(slash + 1) : pluginId;
}

function matchesLegacyOwner(widgetId: string, pluginId: string): boolean {
  if (widgetId === pluginId) return true;
  const short = pluginShortName(pluginId);
  if (!short) return false;
  return (
    widgetId === short ||
    widgetId.startsWith(`${short}-`) ||
    widgetId.startsWith(`${short}:`) ||
    widgetId.startsWith(`${short}.`)
  );
}

export function ownerPluginOfItem(
  item: Pick<DesktopWidgetItem, "id" | "widgetId" | "pluginId">,
  knownPluginIds: readonly string[] = [],
): string {
  if (item.pluginId && item.pluginId.trim() !== "") return item.pluginId.trim();
  const wid = widgetIdOf(item);
  if (STARTER_IDS.has(wid)) return BUILTIN_DESKTOP_WIDGETS_OWNER;
  const matched = knownPluginIds.find((id) => id !== BUILTIN_DESKTOP_WIDGETS_OWNER && matchesLegacyOwner(wid, id));
  return matched ?? BUILTIN_DESKTOP_WIDGETS_OWNER;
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
): ResolvedDisplay {
  const preferred = itemMonitorKey ?? fallbackMonitorKey;
  if (displays.length === 0) {
    return {
      displayId: preferred ?? "primary",
      monitorKey: preferred ?? null,
      canvasWidth: 1280,
      canvasHeight: 800,
    };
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
): ResolvedDisplay {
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
  const found = displays.find((d) => d.id === trimmed);
  if (!found) throw logicError("bad-params", `unknown display "${trimmed}"`, { display: trimmed });
  return {
    displayId: found.id,
    monitorKey: found.monitorKey,
    canvasWidth: found.logicalWorkWidth > 0 ? found.logicalWorkWidth : 1280,
    canvasHeight: found.logicalWorkHeight > 0 ? found.logicalWorkHeight : 800,
  };
}

export function toPublicInstance(
  item: DesktopWidgetItem,
  settings: DesktopWidgetsSettings,
  displays: readonly HostDisplayRecord[],
  knownPluginIds: readonly string[] = [],
): PublicDesktopWidgetInstance {
  const resolved = resolveDisplayByMonitorKey(item.monitorKey, settings.monitorKey, displays);
  const dims = desktopWidgetDimensions(item.size, item);
  return {
    instanceId: item.id,
    widgetId: widgetIdOf(item),
    ownerPlugin: ownerPluginOfItem(item, knownPluginIds),
    display: resolved.displayId,
    size: item.size,
    bounds: { x: item.x, y: item.y, width: dims.width, height: dims.height },
    chrome: item.appearance?.material === "frameless" ? "frameless" : "glass",
    locked: settings.locked,
    hidden: item.hidden === true,
    config: item.config ? { ...item.config } : {},
  };
}

export function listPublicInstances(
  raw: string | null | undefined,
  displays: readonly HostDisplayRecord[],
  knownPluginIds: readonly string[] = [],
): PublicDesktopWidgetInstance[] {
  if (raw === null || raw === undefined || raw.trim() === "") return [];
  const settings = parseDesktopWidgetsSettings(raw);
  return settings.widgets.map((item) => toPublicInstance(item, settings, displays, knownPluginIds));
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
