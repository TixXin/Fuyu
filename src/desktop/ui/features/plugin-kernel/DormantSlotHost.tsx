import { useEffect, useState } from "react";
import type { ClientEntry, ClientStatus, DormantSlotEntry } from "@fuyu/plugin-base/client";
import type { SlotRegistry } from "@fuyu/plugin-base/client/slots";
import { Spinner } from "@fuyu/plugin-base/client/ui";
import { isPluginWaking, shouldRemoveDormantPlaceholder } from "./dormantSlots.ts";
import { PluginIcon } from "./PluginIcon";
import { slotSurfaceOf, type SlotSurface } from "./slotPointsRegistry.ts";
import { localizedTitle } from "./slotTitle";
import { useLocale, useTranslation } from "../../i18n";

const PAGE_SLOT = "island.page/v1";
const HEADER_SLOT = "island.header/v1";
const SIDE_DOCK_ACTION_SLOT = "side-dock.action/v1";

const SKIPPED_PLACEHOLDER_SLOTS = new Set<string>([
  "island.collapsed/v1",
  "island.collapsed-center/v1",
  "island.runner/v1",
  "island.overlay/v1",
  "island.dev/v1",
  "settings.runner/v1",
  "settings.category/v1",
  "settings.section/v1",
  "settings.layout/v1",
]);

type WakeFn = (plugin: string) => Promise<boolean>;

export interface DormantPlaceholderOptions {
  surfaces?: readonly SlotSurface[];
  targetWindow?: string;
}

interface PlaceholderRecord {
  key: string;
  slot: string;
  plugin: string;
  component: unknown;
  dispose: () => void;
}

function createDormantViewComponent(plugin: string, wake: WakeFn) {
  return function DormantViewPlaceholder() {
    const text = useTranslation().island;
    useEffect(() => {
      void wake(plugin);
    }, []);
    return (
      <div
        className="plugin-slot__loading"
        role="status"
        data-dormant-waking={plugin}
        style={{ display: "flex", alignItems: "center", justifyContent: "center", gap: 8, height: "100%", minHeight: 96, color: "var(--fuyu-plugin-text-muted)", fontSize: 13 }}
      >
        <Spinner size="sm" />
        <span>{text.pluginLoading}</span>
      </div>
    );
  };
}

function createDormantHeaderComponent(entry: DormantSlotEntry, wake: WakeFn) {
  return function DormantHeaderPlaceholder() {
    const { locale } = useLocale();
    const [busy, setBusy] = useState(false);
    const label = localizedTitle(entry.displayName, locale) ?? entry.plugin;
    return (
      <button
        type="button"
        className="icon-button"
        data-dormant-header={entry.plugin}
        aria-label={label}
        disabled={busy}
        onClick={(event) => {
          event.stopPropagation();
          setBusy(true);
          void wake(entry.plugin).finally(() => setBusy(false));
        }}
      >
        {busy ? <Spinner size="sm" /> : <PluginIcon icon={undefined} label={label} size={15} strokeWidth={1.8} owner={entry.plugin} />}
      </button>
    );
  };
}

function createDormantSideDockIcon(entry: DormantSlotEntry) {
  return function DormantSideDockIcon({ size = 16, strokeWidth = 1.8 }: { size?: number | string; strokeWidth?: number | string }) {
    const { locale } = useLocale();
    const label = localizedTitle(entry.displayName, locale) ?? entry.plugin;
    return <PluginIcon icon={undefined} label={label} size={typeof size === "number" ? size : 16} strokeWidth={typeof strokeWidth === "number" ? strokeWidth : 1.8} owner={entry.plugin} />;
  };
}

export function createDormantPlaceholderSync(
  registry: SlotRegistry,
  wake: WakeFn,
  options: DormantPlaceholderOptions = {},
) {
  const allowedSurfaces = new Set<SlotSurface>(options.surfaces ?? ["island", "side-dock"]);
  const targetWindow = options.targetWindow ?? "island";
  const active = new Map<string, PlaceholderRecord>();
  const localWaking = new Set<string>();
  let latest: {
    dormant: readonly DormantSlotEntry[];
    activeClients: readonly ClientEntry[];
    loaderStatus: Map<string, ClientStatus>;
  } | null = null;

  const remove = (key: string) => {
    const record = active.get(key);
    if (!record) return;
    active.delete(key);
    record.dispose();
  };

  const hasRealItem = (slot: string, plugin: string, placeholderKey: string) => {
    const holder = active.get(placeholderKey);
    return registry.items(slot).some((item) => item.external && item.owner === plugin && (!holder || item.component !== holder.component));
  };

  const trackWake: WakeFn = (plugin) => {
    localWaking.add(plugin);
    return Promise.resolve(wake(plugin)).finally(() => {
      localWaking.delete(plugin);
      if (latest) sync(latest.dormant, latest.activeClients, latest.loaderStatus);
    });
  };

  const canPlaceInSlot = (slot: string): boolean => {
    if (SKIPPED_PLACEHOLDER_SLOTS.has(slot)) return false;
    const surface = slotSurfaceOf(slot, registry);
    if (!surface || !allowedSurfaces.has(surface)) return false;
    const rule = registry.rule(slot);
    if (rule?.builtinOnly === true || rule?.groupBy !== undefined) return false;
    if (rule?.accepts && !rule.accepts.includes("react")) return false;
    return true;
  };

  const ensure = (slot: string, entry: DormantSlotEntry) => {
    const key = `${slot}:${entry.plugin}`;
    if (active.has(key)) return;
    if (registry.items(slot).some((item) => item.external && item.owner === entry.plugin)) return;
    const component = slot === HEADER_SLOT
      ? createDormantHeaderComponent(entry, trackWake)
      : slot === SIDE_DOCK_ACTION_SLOT
        ? createDormantSideDockIcon(entry)
        : createDormantViewComponent(entry.plugin, trackWake);
    const item = slot === PAGE_SLOT
      ? { id: entry.plugin, title: entry.displayName ?? entry.plugin, headerDot: true, component }
      : slot === SIDE_DOCK_ACTION_SLOT
        ? { id: entry.plugin, label: entry.displayName ?? entry.plugin, run: () => trackWake(entry.plugin).then(() => undefined), component }
        : { id: entry.plugin, title: entry.displayName ?? entry.plugin, component };
    let dispose: () => void;
    try {
      dispose = registry.add(slot, item, entry.plugin, { external: true });
    } catch {
      return;
    }
    active.set(key, { key, slot, plugin: entry.plugin, component, dispose });
  };

  function sync(dormant: readonly DormantSlotEntry[], activeClients: readonly ClientEntry[], loaderStatus: Map<string, ClientStatus>) {
    latest = { dormant, activeClients, loaderStatus };
    const wantedKeys = new Set<string>();
    for (const entry of dormant) {
      const hasMatchingWindow = entry.windows.includes(targetWindow) || entry.slots.some((slot) => {
        const surface = slotSurfaceOf(slot, registry);
        return Boolean(surface && allowedSurfaces.has(surface));
      });
      if (!hasMatchingWindow) continue;
      for (const slot of entry.slots) {
        if (!canPlaceInSlot(slot)) continue;
        const key = `${slot}:${entry.plugin}`;
        wantedKeys.add(key);
        ensure(slot, entry);
      }
    }
    for (const [key, record] of [...active.entries()]) {
      if (
        shouldRemoveDormantPlaceholder({
          wanted: wantedKeys.has(key),
          hasRealItem: hasRealItem(record.slot, record.plugin, key),
          waking: localWaking.has(record.plugin) || isPluginWaking(record.plugin),
          activeClients,
          loaderStatus,
          plugin: record.plugin,
          targetWindow,
        })
      ) {
        remove(key);
      }
    }
  }

  return {
    sync,
    resync() {
      if (latest) sync(latest.dormant, latest.activeClients, latest.loaderStatus);
    },
    dispose() {
      localWaking.clear();
      latest = null;
      for (const key of [...active.keys()]) remove(key);
    },
  };
}
