import { builtinWidgetIdsFromManifest, starterDesktopWidgetsFromManifest } from "./manifestCatalog.ts";
import { widgetIdOf } from "./model.ts";
import type { DesktopWidgetItem } from "./types.ts";

export type RegisteredDesktopWidget = { readonly id: string; readonly owner: string };

const BUILTIN_WIDGET_IDS: ReadonlySet<string> = builtinWidgetIdsFromManifest();
const STARTERS = starterDesktopWidgetsFromManifest();
const STARTER_OWNERS: ReadonlyMap<string, string> = new Map(STARTERS.map((entry) => [entry.id, entry.owner]));

export function pluginIdOf(item: DesktopWidgetItem): string {
  const widgetId = widgetIdOf(item);
  return STARTER_OWNERS.get(widgetId) ?? item.pluginId ?? widgetId;
}

export function firstWidgetIdOf(pluginId: string, registered: readonly RegisteredDesktopWidget[]): string {
  return registered.find((widget) => widget.owner === pluginId)?.id
    ?? STARTERS.find((entry) => entry.owner === pluginId)?.id
    ?? pluginId;
}

export function settlePluginWidgetIds(
  widgets: DesktopWidgetItem[],
  registered: readonly RegisteredDesktopWidget[],
): DesktopWidgetItem[] {
  let changed = false;
  const next = widgets.map((item) => {
    const owner = item.pluginId ?? widgetIdOf(item);
    if (widgetIdOf(item) !== owner || BUILTIN_WIDGET_IDS.has(owner)) return item;
    const own = registered.filter((widget) => widget.owner === owner);
    if (own.length === 0 || own.some((widget) => widget.id === owner)) return item;
    changed = true;
    return { ...item, widgetId: own[0].id, pluginId: owner };
  });
  return changed ? next : widgets;
}

export function standsForWholePlugin(
  widget: RegisteredDesktopWidget,
  listed: readonly RegisteredDesktopWidget[],
): boolean {
  return widget.id === widget.owner && listed.filter((other) => other.owner === widget.owner).length === 1;
}
