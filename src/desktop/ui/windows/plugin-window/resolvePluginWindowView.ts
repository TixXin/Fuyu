import type { ClientEntry } from "@fuyu/plugin-base/client";
import type { SlotRegistry } from "@fuyu/plugin-base/client/slots";
import {
  declaredSlotPointsOfOwner,
  selectWindowClients,
  type DeclaredSlotPoint,
} from "../../features/plugin-kernel/slotPointsRegistry.ts";
import type { PluginWindowViewMeta, SlotEntry } from "../../features/plugin-kernel/slots.ts";

const BUILTIN_PLUGIN_WINDOW_SLOT = "plugin-window.view/v1";

export function selectPluginWindowClients(
  clients: readonly ClientEntry[],
  {
    plugin,
    slot = "",
    registry,
    declared,
  }: {
    plugin: string;
    slot?: string;
    registry: SlotRegistry;
    declared?: Readonly<Record<string, DeclaredSlotPoint>>;
  },
): ClientEntry[] {
  const windowClients = selectWindowClients(clients, "plugin-window", registry);
  if (!plugin) return [];
  const allOwned = ownedPluginWindowSlots(plugin, registry, declared);
  const activeOwned = slot ? (allOwned.includes(slot) ? [slot] : []) : allOwned;
  const ownedSet = new Set(activeOwned);
  return windowClients.filter((entry) => {
    if (entry.plugin === plugin) return true;
    if (ownedSet.size === 0 || !Array.isArray(entry.slots)) return false;
    return entry.slots.some((s) => ownedSet.has(s));
  });
}

export interface ResolvePluginWindowInput<P extends object = Record<string, unknown>> {
  plugin: string;
  windowId: string;
  slot?: string;
  viewEntries: readonly SlotEntry<P, PluginWindowViewMeta>[];
  registry: SlotRegistry;
}

export interface ResolvedPluginWindowView<P extends object = Record<string, unknown>> {
  mode: "own-view" | "hosted-slots" | "empty";
  ownEntry: SlotEntry<P, PluginWindowViewMeta> | undefined;
  hostedSlots: readonly string[];
}

export function findOwnPluginWindowEntry<P extends object>(
  entries: readonly SlotEntry<P, PluginWindowViewMeta>[],
  plugin: string,
  windowId: string,
): SlotEntry<P, PluginWindowViewMeta> | undefined {
  if (!plugin) return undefined;
  if (!windowId) return entries.find((entry) => entry.owner === plugin);
  return (
    entries.find(
      (entry) =>
        entry.owner === plugin &&
        (entry.windowId === windowId || entry.id === windowId || entry.id === `${plugin}:${windowId}`),
    ) ?? entries.find((entry) => entry.owner === plugin && entry.windowId === undefined && entry.id === "default")
  );
}

export function ownedPluginWindowSlots(
  plugin: string,
  registry: SlotRegistry,
  declared?: Readonly<Record<string, DeclaredSlotPoint>>,
): string[] {
  if (!plugin || registry.disabledOwners().includes(plugin)) return [];
  const fromRegistry = registry
    .names("plugin-window")
    .filter((name) => name !== BUILTIN_PLUGIN_WINDOW_SLOT && registry.rule(name)?.owner === plugin);
  const fromDeclared = declared
    ? Object.entries(declared)
        .filter(([, spec]) => spec.owner === plugin && spec.active !== false && spec.surface === "plugin-window")
        .map(([slotName]) => slotName)
    : declaredSlotPointsOfOwner(plugin, "plugin-window");
  return [...new Set([...fromRegistry, ...fromDeclared])];
}

export function filterHostedSlotEntries<P extends object>(
  items: readonly SlotEntry<P, PluginWindowViewMeta>[],
  windowId: string,
  slotName: string,
): readonly SlotEntry<P, PluginWindowViewMeta>[] {
  if (!windowId || windowId === slotName) return items;
  const targeted = items.filter((item) => item.windowId === windowId);
  return targeted.length > 0 ? targeted : items.filter((item) => item.windowId === undefined);
}

export function resolvePluginWindowView<P extends object = Record<string, unknown>>({
  plugin,
  windowId,
  slot = "",
  viewEntries,
  registry,
}: ResolvePluginWindowInput<P>): ResolvedPluginWindowView<P> {
  if (!plugin) return { mode: "empty", ownEntry: undefined, hostedSlots: [] };
  const ownEntry = findOwnPluginWindowEntry(viewEntries, plugin, windowId);
  const ownedSlots = ownedPluginWindowSlots(plugin, registry);
  if (ownedSlots.length === 0) {
    return { mode: ownEntry ? "own-view" : "empty", ownEntry, hostedSlots: [] };
  }
  if (slot) {
    if (!ownedSlots.includes(slot)) {
      return { mode: ownEntry ? "own-view" : "empty", ownEntry, hostedSlots: [] };
    }
    return { mode: "hosted-slots", ownEntry, hostedSlots: [slot] };
  }
  if (windowId && ownedSlots.includes(windowId)) {
    return { mode: "hosted-slots", ownEntry, hostedSlots: [windowId] };
  }
  if (ownEntry) {
    return { mode: "own-view", ownEntry, hostedSlots: [] };
  }
  return { mode: "hosted-slots", ownEntry: undefined, hostedSlots: ownedSlots };
}
