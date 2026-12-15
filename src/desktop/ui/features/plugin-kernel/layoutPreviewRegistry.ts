import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import type { Translations } from "../../i18n";
import type { PlatformFeature } from "../../lib/platform";
import type { WidgetSizesOf } from "../../lib/settings/customPanels";
import type { IslandSettings } from "../../lib/settings/types";
import type { BuiltinPlugin } from "./api";

export type IslandPageLayoutMeta = {
  owner: string;
  icon?: LucideIcon;
  headerDot: boolean;
  platform?: PlatformFeature;
  fallback?: (settings: IslandSettings) => boolean;
  needs?: (settings: IslandSettings) => boolean;
};

export type CollapsedPreviewGlyphRenderer = (id: string) => ReactNode | null;

export type CollapsedLayoutItemsContributor = (context: {
  plugins: readonly BuiltinPlugin[] | null;
  t: Translations;
}) => readonly [string, string][];

export type LayoutAvailabilityStore = {
  readonly owner?: string;
  probe: () => void;
  subscribe: (listener: () => void) => () => void;
  available: () => boolean | null;
};

const glyphRenderers = new Map<string, CollapsedPreviewGlyphRenderer>();
const layoutItemContributors = new Map<string, CollapsedLayoutItemsContributor>();
const collapsedAvailability = new Map<string, LayoutAvailabilityStore>();
const widgetAvailability = new Map<string, LayoutAvailabilityStore>();

export function registerCollapsedPreviewGlyph(key: string, render: CollapsedPreviewGlyphRenderer) {
  glyphRenderers.set(key, render);
  return () => {
    if (glyphRenderers.get(key) === render) glyphRenderers.delete(key);
  };
}

export function renderCollapsedPreviewGlyph(id: string): ReactNode | null {
  const exact = glyphRenderers.get(id);
  if (exact) {
    const rendered = exact(id);
    if (rendered !== null) return rendered;
  }
  for (const [key, render] of glyphRenderers) {
    if (key === id) continue;
    const rendered = render(id);
    if (rendered !== null) return rendered;
  }
  return null;
}

export function registerCollapsedLayoutItems(id: string, contributor: CollapsedLayoutItemsContributor) {
  layoutItemContributors.set(id, contributor);
  return () => {
    if (layoutItemContributors.get(id) === contributor) layoutItemContributors.delete(id);
  };
}

export function collectCollapsedLayoutItems(plugins: readonly BuiltinPlugin[] | null, t: Translations): [string, string][] {
  const out: [string, string][] = [];
  for (const contributor of layoutItemContributors.values()) {
    for (const entry of contributor({ plugins, t })) out.push(entry);
  }
  return out;
}

export function registerCollapsedItemAvailability(itemId: string, store: LayoutAvailabilityStore) {
  collapsedAvailability.set(itemId, store);
  return () => {
    if (collapsedAvailability.get(itemId) === store) collapsedAvailability.delete(itemId);
  };
}

export function registerWidgetAvailability(widgetId: string, store: LayoutAvailabilityStore) {
  widgetAvailability.set(widgetId, store);
  return () => {
    if (widgetAvailability.get(widgetId) === store) widgetAvailability.delete(widgetId);
  };
}

function storeEnabled(store: LayoutAvailabilityStore, isEnabled?: (owner: string) => boolean): boolean {
  return !store.owner || !isEnabled || isEnabled(store.owner);
}

function allAvailabilityStores(isEnabled?: (owner: string) => boolean): LayoutAvailabilityStore[] {
  return [...new Set([...collapsedAvailability.values(), ...widgetAvailability.values()])].filter((store) => storeEnabled(store, isEnabled));
}

export function probeLayoutAvailability(isEnabled?: (owner: string) => boolean) {
  for (const store of allAvailabilityStores(isEnabled)) store.probe();
}

export function subscribeLayoutAvailability(listener: () => void, isEnabled?: (owner: string) => boolean) {
  const unsubs = allAvailabilityStores(isEnabled).map((store) => store.subscribe(listener));
  return () => {
    for (const unsub of unsubs) unsub();
  };
}

export function layoutAvailabilitySnapshot(isEnabled?: (owner: string) => boolean): string {
  const hiddenCollapsed = [...collapsedAvailability.entries()]
    .filter(([, store]) => storeEnabled(store, isEnabled) && store.available() === false)
    .map(([id]) => id)
    .sort();
  const hiddenWidgets = [...widgetAvailability.entries()]
    .filter(([, store]) => storeEnabled(store, isEnabled) && store.available() === false)
    .map(([id]) => id)
    .sort();
  return `${hiddenCollapsed.join(",")}|${hiddenWidgets.join(",")}`;
}

export function isCollapsedItemHiddenByAvailability(itemId: string, isEnabled?: (owner: string) => boolean): boolean {
  const store = collapsedAvailability.get(itemId);
  return store && storeEnabled(store, isEnabled) ? store.available() === false : false;
}

export function filterUnavailableWidgetSizes(sizesOf: WidgetSizesOf, isEnabled?: (owner: string) => boolean): WidgetSizesOf {
  return (widgetId) => {
    const store = widgetAvailability.get(widgetId);
    if (store && storeEnabled(store, isEnabled) && store.available() === false) return null;
    return sizesOf(widgetId);
  };
}
