import { measureWidgetConfigBytes, utf8ByteLength } from "./appearance.ts";
import {
  MAX_DESKTOP_PLUGIN_CONFIG_BYTES,
  MAX_DESKTOP_WIDGETS_LAYOUT_BYTES,
  MAX_DESKTOP_WIDGET_CONFIG_BYTES,
} from "./constants.ts";
import {
  desktopWidgetDimensions,
  parseDesktopWidgetsSettings,
  widgetIdOf,
} from "./model.ts";
import {
  desiredOriginForAnchor,
  fitsDesktopCanvas,
  logicError,
  resolveDisplayByMonitorKey,
  resolveRequestedDisplay,
  toPublicDisplays,
  type HostDisplayRecord,
  type PublicDesktopDisplay,
  type ResolvedDisplay,
} from "./serviceDisplays.ts";
import {
  STARTER_DESKTOP_WIDGETS,
  type DesktopWidgetItem,
  type DesktopWidgetRect,
  type DesktopWidgetSize,
  type DesktopWidgetsSettings,
} from "./types.ts";

export {
  desiredOriginForAnchor,
  fitsDesktopCanvas,
  logicError,
  resolveDisplayByMonitorKey,
  resolveRequestedDisplay,
  toPublicDisplays,
  type HostDisplayRecord,
  type PublicDesktopDisplay,
  type ResolvedDisplay,
};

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

export function assertPluginConfigBudgets(
  settings: DesktopWidgetsSettings,
  knownPluginIds: readonly string[] = [],
  ownedWidgetsByPlugin?: ReadonlyMap<string, ReadonlySet<string>>,
): void {
  const totals = new Map<string, number>();
  for (const item of settings.widgets) {
    if (!item.config) continue;
    const owner = ownerPluginOfItem(item, knownPluginIds, ownedWidgetsByPlugin);
    if (owner === BUILTIN_DESKTOP_WIDGETS_OWNER) continue;
    const next = (totals.get(owner) ?? 0) + measureWidgetConfigBytes(item.config);
    if (next > MAX_DESKTOP_PLUGIN_CONFIG_BYTES) {
      throw logicError(
        "too-large",
        `plugin "${owner}" widget configs total ${next} bytes, exceeding the ${MAX_DESKTOP_PLUGIN_CONFIG_BYTES}-byte per-plugin budget`,
        { pluginId: owner, bytes: next, limit: MAX_DESKTOP_PLUGIN_CONFIG_BYTES },
      );
    }
    totals.set(owner, next);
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

export function ownerPluginOfItem(
  item: Pick<DesktopWidgetItem, "id" | "widgetId" | "pluginId">,
  knownPluginIds: readonly string[] = [],
  ownedWidgetsByPlugin?: ReadonlyMap<string, ReadonlySet<string>>,
): string {
  if (item.pluginId && item.pluginId.trim() !== "") return item.pluginId.trim();
  const wid = widgetIdOf(item);
  if (BUILTIN_WIDGET_IDS.has(wid)) return BUILTIN_DESKTOP_WIDGETS_OWNER;
  const candidates = new Set<string>();
  if (ownedWidgetsByPlugin) {
    for (const [pluginId, widgetIds] of ownedWidgetsByPlugin.entries()) {
      if (pluginId !== BUILTIN_DESKTOP_WIDGETS_OWNER && widgetIds.has(wid)) {
        candidates.add(pluginId);
      }
    }
  }
  for (const id of knownPluginIds) {
    if (id !== BUILTIN_DESKTOP_WIDGETS_OWNER && wid === id) {
      candidates.add(id);
    }
  }
  if (candidates.size === 1) {
    for (const soleOwner of candidates) return soleOwner;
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
  if (input.callerPlugin === BUILTIN_DESKTOP_WIDGETS_OWNER) return true;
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
