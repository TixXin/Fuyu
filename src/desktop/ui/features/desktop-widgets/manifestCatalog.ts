import builtinsCatalog from "../builtins.json" with { type: "json" };
import type { DesktopWidgetSize } from "./types.ts";

export type StarterDesktopWidgetTextKey =
  | "todos"
  | "nextMeeting"
  | "monthCalendar"
  | "weather"
  | "timer"
  | "systemStatus"
  | "nowPlaying"
  | "lyrics";

export type StarterDesktopWidgetEntry = {
  id: string;
  owner: string;
  textKey: StarterDesktopWidgetTextKey;
  defaultSize: DesktopWidgetSize;
  sizes: readonly DesktopWidgetSize[];
  order: number;
};

type RawManifestWidget = {
  id?: unknown;
  pluginId?: unknown;
  textKey?: unknown;
  defaultSize?: unknown;
  sizes?: unknown;
  order?: unknown;
};

type RawManifestPlugin = {
  id?: unknown;
  desktopWidgets?: unknown;
  recommendedMarketWidgets?: unknown;
};

const VALID_STARTER_KEYS = new Set<StarterDesktopWidgetTextKey>([
  "todos",
  "nextMeeting",
  "monthCalendar",
  "weather",
  "timer",
  "systemStatus",
  "nowPlaying",
  "lyrics",
]);

const VALID_SIZES = new Set<DesktopWidgetSize>(["s", "m", "l", "w", "xl"]);

function asSize(value: unknown, fallback: DesktopWidgetSize = "m"): DesktopWidgetSize {
  return typeof value === "string" && VALID_SIZES.has(value as DesktopWidgetSize)
    ? (value as DesktopWidgetSize)
    : fallback;
}

function readRawPlugins(catalog: { plugins?: unknown } = builtinsCatalog): readonly RawManifestPlugin[] {
  return Array.isArray(catalog?.plugins) ? (catalog.plugins as RawManifestPlugin[]) : [];
}

export function starterDesktopWidgetsFromManifest(
  catalog: { plugins?: unknown } = builtinsCatalog,
): StarterDesktopWidgetEntry[] {
  const entries: StarterDesktopWidgetEntry[] = [];
  for (const plugin of readRawPlugins(catalog)) {
    const pluginId = typeof plugin?.id === "string" ? plugin.id : "";
    if (!pluginId) continue;
    const lists = [
      ...(Array.isArray(plugin.desktopWidgets) ? (plugin.desktopWidgets as RawManifestWidget[]) : []),
      ...(Array.isArray(plugin.recommendedMarketWidgets)
        ? (plugin.recommendedMarketWidgets as RawManifestWidget[])
        : []),
    ];
    for (const widget of lists) {
      const id = typeof widget?.id === "string" ? widget.id.trim() : "";
      const textKey = widget?.textKey;
      if (!id || typeof textKey !== "string" || !VALID_STARTER_KEYS.has(textKey as StarterDesktopWidgetTextKey)) {
        continue;
      }
      const defaultSize = asSize(widget.defaultSize, "m");
      const sizes = Array.isArray(widget.sizes)
        ? widget.sizes
            .filter((s): s is DesktopWidgetSize => typeof s === "string" && VALID_SIZES.has(s as DesktopWidgetSize))
        : [defaultSize];
      const owner = typeof widget.pluginId === "string" && widget.pluginId.trim()
        ? widget.pluginId.trim()
        : pluginId;
      const order = typeof widget.order === "number" && Number.isFinite(widget.order) ? widget.order : 999;
      entries.push({
        id,
        owner,
        textKey: textKey as StarterDesktopWidgetTextKey,
        defaultSize,
        sizes: sizes.length > 0 ? sizes : [defaultSize],
        order,
      });
    }
  }
  return entries.sort((a, b) => a.order - b.order);
}

export function builtinWidgetIdsFromManifest(
  catalog: { plugins?: unknown } = builtinsCatalog,
): Set<string> {
  const ids = new Set<string>();
  for (const plugin of readRawPlugins(catalog)) {
    const lists = [
      ...(Array.isArray(plugin?.desktopWidgets) ? (plugin.desktopWidgets as RawManifestWidget[]) : []),
      ...(Array.isArray(plugin?.recommendedMarketWidgets)
        ? (plugin.recommendedMarketWidgets as RawManifestWidget[])
        : []),
    ];
    for (const item of lists) {
      if (typeof item?.id === "string" && item.id.trim()) {
        ids.add(item.id.trim());
      }
    }
  }
  return ids;
}
