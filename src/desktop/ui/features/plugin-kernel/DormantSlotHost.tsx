import { useEffect, useState, type ComponentType } from "react";
import type { ClientEntry, ClientStatus, DormantSlotEntry } from "@fuyu/plugin-base/client";
import type { SlotRegistry } from "@fuyu/plugin-base/client/slots";
import { Spinner } from "@fuyu/plugin-base/client/ui";
import { PluginIcon } from "./PluginIcon";
import { localizedTitle } from "./slotTitle";
import { useLocale } from "../../i18n";

const PAGE_SLOT = "island.page/v1";
const HEADER_SLOT = "island.header/v1";

type WakeFn = (plugin: string) => Promise<boolean>;

interface PlaceholderRecord {
  key: string;
  slot: string;
  plugin: string;
  dispose: () => void;
}

function createDormantPageComponent(plugin: string, registry: SlotRegistry, wake: WakeFn) {
  return function DormantPagePlaceholder(props: Record<string, unknown>) {
    const [, setTick] = useState(0);
    useEffect(() => {
      void wake(plugin);
      return registry.subscribe((slot) => {
        if (slot === PAGE_SLOT) setTick((value) => value + 1);
      });
    }, []);
    const real = registry
      .items(PAGE_SLOT)
      .find((item) => item.external && item.owner === plugin && item.id !== plugin);
    if (real) {
      const RealComponent = real.component as ComponentType<Record<string, unknown>>;
      return <RealComponent {...props} />;
    }
    return (
      <div className="plugin-slot__loading" data-dormant-waking={plugin} style={{ display: "flex", alignItems: "center", justifyContent: "center", height: "100%", minHeight: 96 }}>
        <Spinner size="sm" />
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

  const remove = (key: string) => {
    const record = active.get(key);
    if (!record) return;
    active.delete(key);
    record.dispose();
  };

  const hasRealItem = (slot: string, plugin: string, placeholderKey: string) => {
    const holder = active.get(placeholderKey);
    return registry.items(slot).some((item) => item.external && item.owner === plugin && (!holder || item.id !== plugin));
  };

  const pluginSettled = (plugin: string, activeClients: readonly ClientEntry[], loaderStatus: Map<string, ClientStatus>) => {
    const client = activeClients.find((item) => item.plugin === plugin && item.window === "island");
    if (!client) return true;
    const status = loaderStatus.get(client.id);
    return status?.state === "running" || status?.state === "failed";
  };

  const ensure = (slot: string, entry: DormantSlotEntry) => {
    const key = `${slot}:${entry.plugin}`;
    if (active.has(key)) return;
    if (registry.items(slot).some((item) => item.external && item.owner === entry.plugin)) return;
    const component = slot === PAGE_SLOT
      ? createDormantPageComponent(entry.plugin, registry, wake)
      : createDormantHeaderComponent(entry, wake);
    const item = slot === PAGE_SLOT
      ? { id: entry.plugin, title: entry.displayName ?? entry.plugin, headerDot: true, component }
      : { id: entry.plugin, component };
    const dispose = registry.add(slot, item, entry.plugin, { external: true });
    active.set(key, { key, slot, plugin: entry.plugin, dispose });
  };

  return {
    sync(dormant: readonly DormantSlotEntry[], activeClients: readonly ClientEntry[], loaderStatus: Map<string, ClientStatus>) {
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
        if (wantedKeys.has(key)) continue;
        if (hasRealItem(record.slot, record.plugin, key) || pluginSettled(record.plugin, activeClients, loaderStatus)) {
          remove(key);
        }
      }
    },
    dispose() {
      for (const key of [...active.keys()]) remove(key);
    },
  };
}
