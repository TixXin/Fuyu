import { measureWidgetConfigBytes, utf8ByteLength } from "./appearance.ts";
import {
  DESKTOP_CANVAS_MARGIN,
  MAX_DESKTOP_WIDGETS_LAYOUT_BYTES,
  MAX_DESKTOP_WIDGET_CONFIG_BYTES,
} from "./constants.ts";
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
export const BUILTIN_WIDGET_IDS: ReadonlySet<string> = new Set([
  ...STARTER_DESKTOP_WIDGETS.map((item) => item.id),
  "actions",
  "session-count",
  "clipboard-recent",
  "shelf",
  "music",
  "lyrics",
  "unread",
  "peripheral-battery",
  "screenshot-recent",
  "levels",
  "battery",
  "network",
  "launcher",
  "stopwatch",
  "translate",
  "today",
  "pomodoro",
  "streak",
  "focus-stats",
  "habits",
  "water",
  "note",
  "countdown",
  "world-clock",
  "sun",
  "year-progress",
  "usage:claudeCode",
  "usage:codex",
  "usage:antigravity",
  "usage:glm",
  "usage:kimi",
  "usage:cursor",
]);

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

export function assertConfigSize(config: Record<string, unknown> | undefined): void {
  if (!config) return;
  const bytes = measureWidgetConfigBytes(config);
  if (bytes > MAX_DESKTOP_WIDGET_CONFIG_BYTES) {
    throw logicError(
      "too-large",
      `widget config is ${bytes} bytes, exceeding the ${MAX_DESKTOP_WIDGET_CONFIG_BYTES}-byte limit`,
      { bytes, limit: MAX_DESKTOP_WIDGET_CONFIG_BYTES },
    );
  }
}

export function assertLayoutSize(raw: string): void {
  const bytes = utf8ByteLength(raw);
  if (bytes > MAX_DESKTOP_WIDGETS_LAYOUT_BYTES) {
    throw logicError(
      "too-large",
      `desktop widgets layout is ${bytes} bytes, exceeding the ${MAX_DESKTOP_WIDGETS_LAYOUT_BYTES}-byte limit`,
      { bytes, limit: MAX_DESKTOP_WIDGETS_LAYOUT_BYTES },
    );
  }
}

export function fitsDesktopCanvas(width: number, height: number, canvasWidth: number, canvasHeight: number): boolean {
  return (
    width + DESKTOP_CANVAS_MARGIN * 2 <= canvasWidth &&
    height + DESKTOP_CANVAS_MARGIN * 2 <= canvasHeight
  );
}

export function desiredOriginForAnchor(
  anchor: string,
  width: number,
  height: number,
  canvasWidth: number,
  canvasHeight: number,
): { x: number; y: number } {
  const rightX = Math.max(DESKTOP_CANVAS_MARGIN, canvasWidth - width - 32);
  const bottomY = Math.max(DESKTOP_CANVAS_MARGIN, canvasHeight - height - 32);
  switch (anchor) {
    case "top-left":
      return { x: DESKTOP_CANVAS_MARGIN, y: 32 };
    case "bottom-left":
      return { x: DESKTOP_CANVAS_MARGIN, y: bottomY };
    case "bottom-right":
      return { x: rightX, y: bottomY };
    case "center":
      return { x: (canvasWidth - width) / 2, y: (canvasHeight - height) / 2 };
    default:
      return { x: rightX, y: 32 };
  }
}

export function ownerPluginOfItem(
  item: Pick<DesktopWidgetItem, "id" | "widgetId" | "pluginId">,
  knownPluginIds: readonly string[] = [],
  ownedWidgetsByPlugin?: ReadonlyMap<string, ReadonlySet<string>>,
): string {
  if (item.pluginId && item.pluginId.trim() !== "") return item.pluginId.trim();
  const wid = widgetIdOf(item);
  if (BUILTIN_WIDGET_IDS.has(wid)) return BUILTIN_DESKTOP_WIDGETS_OWNER;
  if (ownedWidgetsByPlugin) {
    for (const [pluginId, widgetIds] of ownedWidgetsByPlugin.entries()) {
      if (pluginId !== BUILTIN_DESKTOP_WIDGETS_OWNER && widgetIds.has(wid)) return pluginId;
    }
  }
  const exact = knownPluginIds.find((id) => id !== BUILTIN_DESKTOP_WIDGETS_OWNER && wid === id);
  return exact ?? BUILTIN_DESKTOP_WIDGETS_OWNER;
}

export function isWidgetOwnedByCaller(input: {
  widgetId: string;
  callerPlugin: string;
  canPlaceDesktopWidgets: boolean;
  ownedWidgetIds: ReadonlySet<string> | null;
}): boolean {
  if (!input.canPlaceDesktopWidgets) return false;
  if (input.callerPlugin === BUILTIN_DESKTOP_WIDGETS_OWNER) return true;
  if (BUILTIN_WIDGET_IDS.has(input.widgetId)) {
    return input.callerPlugin.startsWith("@fuyu/") && Boolean(input.ownedWidgetIds?.has(input.widgetId));
  }
  if (!input.ownedWidgetIds) return false;
  return input.ownedWidgetIds.has(input.widgetId);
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
    config: item.config ? { ...item.config } : {},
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
