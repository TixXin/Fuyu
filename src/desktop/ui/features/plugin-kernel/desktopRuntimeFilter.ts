import type { ClientEntry, DormantSlotEntry } from "@fuyu/plugin-base/client";
import { slotSurfaceOf } from "./slotPointsRegistry.ts";

export interface PlacedDesktopWidgetRef {
  widgetId: string;
  pluginId?: string;
}

export interface DesktopPluginFilterInput {
  builtinWidgetIds: ReadonlySet<string>;
  clients: readonly ClientEntry[];
  dormant: readonly DormantSlotEntry[];
  loadedWidgetOwners?: ReadonlyMap<string, string>;
}

export interface DesktopPluginFilterResult {
  activePlugins: Set<string>;
  wakePlugins: Set<string>;
}

export function isDesktopCapableClient(entry: ClientEntry): boolean {
  if (entry.window === "desktop") return true;
  if (entry.desktopWidgets) return true;
  const slots = entry.slots ?? [];
  return slots.some((slot) => slotSurfaceOf(slot) === "desktop" || slot === "island.widget/v1");
}

export function isDesktopSlotPointHost(entry: ClientEntry): boolean {
  if (entry.window !== "desktop" || !entry.slotPoints) return false;
  return Object.values(entry.slotPoints).some((spec) => spec?.surface === "desktop");
}

export function isDesktopWidgetClient(entry: ClientEntry): boolean {
  if (entry.window === "desktop") return true;
  if (entry.desktopWidgets) return true;
  return Boolean(entry.slots?.some((slot) => slotSurfaceOf(slot) === "desktop"));
}

export function isDesktopCapableDormant(entry: DormantSlotEntry): boolean {
  if (entry.windows.includes("desktop")) return true;
  if (entry.desktopWidgets) return true;
  return entry.slots.some((slot) => slotSurfaceOf(slot) === "desktop" || slot === "island.widget/v1");
}

export function pluginShortName(pluginId: string): string {
  const slash = pluginId.indexOf("/");
  return slash >= 0 ? pluginId.slice(slash + 1) : pluginId;
}

export function widgetMatchesPlugin(widgetId: string, pluginId: string, explicitPluginId?: string): boolean {
  if (explicitPluginId) return explicitPluginId === pluginId;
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

export function resolveNeededDesktopPlugins(
  placed: readonly PlacedDesktopWidgetRef[],
  { builtinWidgetIds, clients, dormant, loadedWidgetOwners }: DesktopPluginFilterInput,
): DesktopPluginFilterResult {
  const activePlugins = new Set<string>();
  const wakePlugins = new Set<string>();
  for (const entry of clients) {
    if (isDesktopSlotPointHost(entry)) activePlugins.add(entry.plugin);
  }
  const externalPlaced = placed.filter((item) => Boolean(item.pluginId) || !builtinWidgetIds.has(item.widgetId));
  if (externalPlaced.length === 0) return { activePlugins, wakePlugins };

  const desktopClients = clients.filter(isDesktopCapableClient);
  const desktopDormant = dormant.filter(isDesktopCapableDormant);
  const dormantIds = new Set(desktopDormant.map((entry) => entry.plugin));

  for (const item of externalPlaced) {
    if (item.pluginId) {
      activePlugins.add(item.pluginId);
      if (dormantIds.has(item.pluginId)) wakePlugins.add(item.pluginId);
      continue;
    }
    const knownOwner = loadedWidgetOwners?.get(item.widgetId);
    if (knownOwner) {
      activePlugins.add(knownOwner);
      continue;
    }
    const matchedClients = desktopClients.filter((entry) => widgetMatchesPlugin(item.widgetId, entry.plugin));
    const matchedDormant = desktopDormant.filter((entry) => widgetMatchesPlugin(item.widgetId, entry.plugin));
    if (matchedClients.length > 0 || matchedDormant.length > 0) {
      for (const entry of matchedClients) activePlugins.add(entry.plugin);
      for (const entry of matchedDormant) {
        activePlugins.add(entry.plugin);
        wakePlugins.add(entry.plugin);
      }
      continue;
    }
    for (const entry of desktopClients) {
      if (isDesktopWidgetClient(entry)) activePlugins.add(entry.plugin);
    }
  }
  return { activePlugins, wakePlugins };
}

export function selectDesktopClients(
  clients: readonly ClientEntry[],
  allowedPlugins: ReadonlySet<string>,
): ClientEntry[] {
  if (allowedPlugins.size === 0) return [];
  const chosen = new Map<string, ClientEntry>();
  for (const entry of clients) {
    if (!allowedPlugins.has(entry.plugin)) continue;
    if (entry.window !== "desktop" && entry.window !== "island") continue;
    if (!isDesktopCapableClient(entry)) continue;
    const current = chosen.get(entry.plugin);
    if (!current || (current.window !== "desktop" && entry.window === "desktop")) {
      chosen.set(entry.plugin, entry);
    }
  }
  return [...chosen.values()];
}
