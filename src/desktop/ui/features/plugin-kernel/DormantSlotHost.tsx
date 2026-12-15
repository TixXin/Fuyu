import { useEffect, useState } from "react";
import type { ClientEntry, ClientStatus, DormantSlotEntry } from "@fuyu/plugin-base/client";
import type { SlotRegistry } from "@fuyu/plugin-base/client/slots";
import { Spinner } from "@fuyu/plugin-base/client/ui";
import { isPluginWaking, shouldRemoveDormantPlaceholder } from "./dormantSlots.ts";
import { PluginIcon } from "./PluginIcon";
import { localizedTitle } from "./slotTitle";
import { useLocale, useTranslation } from "../../i18n";

const PAGE_SLOT = "island.page/v1";
const HEADER_SLOT = "island.header/v1";

type WakeFn = (plugin: string) => Promise<boolean>;

interface PlaceholderRecord {
  key: string;
  slot: string;
  plugin: string;
  component: unknown;
  dispose: () => void;
}

function createDormantPageComponent(plugin: string, wake: WakeFn) {
  return function DormantPagePlaceholder() {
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

export function createDormantPlaceholderSync(registry: SlotRegistry, wake: WakeFn) {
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

  const ensure = (slot: string, entry: DormantSlotEntry) => {
    const key = `${slot}:${entry.plugin}`;
    if (active.has(key)) return;
    if (registry.items(slot).some((item) => item.external && item.owner === entry.plugin)) return;
    const component = slot === PAGE_SLOT
      ? createDormantPageComponent(entry.plugin, trackWake)
      : createDormantHeaderComponent(entry, trackWake);
    const item = slot === PAGE_SLOT
      ? { id: entry.plugin, title: entry.displayName ?? entry.plugin, headerDot: true, component }
      : { id: entry.plugin, component };
    const dispose = registry.add(slot, item, entry.plugin, { external: true });
    active.set(key, { key, slot, plugin: entry.plugin, component, dispose });
  };

  function sync(dormant: readonly DormantSlotEntry[], activeClients: readonly ClientEntry[], loaderStatus: Map<string, ClientStatus>) {
    latest = { dormant, activeClients, loaderStatus };
    const wantedKeys = new Set<string>();
    for (const entry of dormant) {
      if (!entry.windows.includes("island")) continue;
      if (entry.slots.includes(PAGE_SLOT)) {
        const key = `${PAGE_SLOT}:${entry.plugin}`;
        wantedKeys.add(key);
        ensure(PAGE_SLOT, entry);
      }
      if (entry.slots.includes(HEADER_SLOT)) {
        const key = `${HEADER_SLOT}:${entry.plugin}`;
        wantedKeys.add(key);
        ensure(HEADER_SLOT, entry);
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
