import { measureWidgetConfigBytes, utf8ByteLength } from "./appearance.ts";
import {
  MAX_DESKTOP_WIDGETS_LAYOUT_BYTES,
  MAX_DESKTOP_WIDGETS_TOTAL_STORAGE_BYTES,
  MAX_DESKTOP_WIDGET_CONFIG_BYTES,
} from "./constants.ts";
import { normalizeDesktopWidgetsSettings, parseDesktopWidgetsSettings } from "./model.ts";
import type { DesktopWidgetItem, DesktopWidgetsSettings } from "./types.ts";

const BUILTIN_OWNER = "desktop-widgets";

function isExternalPluginItem(item: DesktopWidgetItem): boolean {
  const owner = typeof item.pluginId === "string" ? item.pluginId.trim() : "";
  return owner !== "" && owner !== BUILTIN_OWNER;
}

export function assertUserDesktopWidgetsSize(
  settings: DesktopWidgetsSettings,
  raw: string,
): Error | null {
  const totalBytes = utf8ByteLength(raw);
  if (totalBytes > MAX_DESKTOP_WIDGETS_TOTAL_STORAGE_BYTES) {
    return new Error(
      `desktop widgets layout (${totalBytes} bytes) exceeds ${MAX_DESKTOP_WIDGETS_TOTAL_STORAGE_BYTES}-byte storage ceiling`,
    );
  }
  let externalPluginConfigBytes = 0;
  for (const item of settings.widgets) {
    if (!item.config) continue;
    const cfgBytes = measureWidgetConfigBytes(item.config);
    if (isExternalPluginItem(item)) {
      externalPluginConfigBytes += cfgBytes;
    } else if (cfgBytes > MAX_DESKTOP_WIDGET_CONFIG_BYTES) {
      return new Error(
        `desktop widget "${item.id}" config (${cfgBytes} bytes) exceeds ${MAX_DESKTOP_WIDGET_CONFIG_BYTES}-byte limit`,
      );
    }
  }
  const userBytes = Math.max(0, totalBytes - externalPluginConfigBytes);
  if (userBytes > MAX_DESKTOP_WIDGETS_LAYOUT_BYTES) {
    return new Error(
      `desktop widgets user layout (${userBytes} bytes) exceeds ${MAX_DESKTOP_WIDGETS_LAYOUT_BYTES}-byte limit`,
    );
  }
  return null;
}

function sameValue(left: unknown, right: unknown): boolean {
  if (left === right) return true;
  if (left === undefined || right === undefined) return false;
  return JSON.stringify(left) === JSON.stringify(right);
}

function applyFieldIfChanged<K extends keyof DesktopWidgetItem>(
  target: DesktopWidgetItem,
  base: DesktopWidgetItem,
  local: DesktopWidgetItem,
  key: K,
): void {
  if (sameValue(local[key], base[key])) return;
  const nextVal = local[key];
  if (nextVal === undefined) {
    delete target[key];
  } else {
    target[key] = nextVal;
  }
}

function mergeModifiedCard(
  baseItem: DesktopWidgetItem,
  localItem: DesktopWidgetItem,
  authItem: DesktopWidgetItem,
): DesktopWidgetItem {
  if (sameValue(localItem, baseItem)) return authItem;
  const merged: DesktopWidgetItem = { ...authItem };
  if (!merged.widgetId && localItem.widgetId) merged.widgetId = localItem.widgetId;
  if (!merged.pluginId && localItem.pluginId) merged.pluginId = localItem.pluginId;
  applyFieldIfChanged(merged, baseItem, localItem, "size");
  applyFieldIfChanged(merged, baseItem, localItem, "x");
  applyFieldIfChanged(merged, baseItem, localItem, "y");
  applyFieldIfChanged(merged, baseItem, localItem, "width");
  applyFieldIfChanged(merged, baseItem, localItem, "height");
  applyFieldIfChanged(merged, baseItem, localItem, "monitorKey");
  applyFieldIfChanged(merged, baseItem, localItem, "appearance");
  applyFieldIfChanged(merged, baseItem, localItem, "config");
  applyFieldIfChanged(merged, baseItem, localItem, "hidden");
  applyFieldIfChanged(merged, baseItem, localItem, "fresh");
  return merged;
}

export function rebaseDesktopWidgetsSettings(
  baseRaw: string | null,
  localRaw: string,
  authoritativeRaw: string | null,
): DesktopWidgetsSettings {
  const local = parseDesktopWidgetsSettings(localRaw);
  if (authoritativeRaw === null || authoritativeRaw.trim() === "") {
    return local;
  }
  const auth = parseDesktopWidgetsSettings(authoritativeRaw);
  const base = baseRaw !== null && baseRaw.trim() !== "" ? parseDesktopWidgetsSettings(baseRaw) : null;
  if (!base) {
    const authIds = new Set(auth.widgets.map((item) => item.id));
    const localById = new Map(local.widgets.map((item) => [item.id, item]));
    const widgets = [
      ...auth.widgets.map((item) => localById.get(item.id) ?? item),
      ...local.widgets.filter((item) => !authIds.has(item.id)),
    ];
    return normalizeDesktopWidgetsSettings({ ...local, widgets });
  }

  const enabled = local.enabled !== base.enabled ? local.enabled : auth.enabled;
  const monitorKey = local.monitorKey !== base.monitorKey ? local.monitorKey : auth.monitorKey;
  const locked = local.locked !== base.locked ? local.locked : auth.locked;
  const opacity = local.opacity !== base.opacity ? local.opacity : auth.opacity;

  const baseById = new Map(base.widgets.map((item) => [item.id, item]));
  const localById = new Map(local.widgets.map((item) => [item.id, item]));
  const authIds = new Set(auth.widgets.map((item) => item.id));

  const widgets: DesktopWidgetItem[] = [];
  for (const authItem of auth.widgets) {
    const baseItem = baseById.get(authItem.id);
    const localItem = localById.get(authItem.id);
    if (baseItem && !localItem) {
      continue;
    }
    if (!baseItem) {
      widgets.push(localItem ? { ...authItem, ...localItem, config: authItem.config ?? localItem.config } : authItem);
      continue;
    }
    widgets.push(mergeModifiedCard(baseItem, localItem!, authItem));
  }

  for (const localItem of local.widgets) {
    if (!baseById.has(localItem.id) && !authIds.has(localItem.id)) {
      widgets.push(localItem);
    }
  }

  return normalizeDesktopWidgetsSettings({
    enabled,
    monitorKey,
    locked,
    opacity,
    widgets,
  });
}
