import { useEffect, useMemo } from "react";
import { Spinner } from "@fuyu/plugin-base/client/ui";
import { dormantSectionOwners, useDormantSlots, usePluginWaking, wakePluginClient } from "../../features/plugin-kernel/dormantSlots";
import { settingsSections } from "../../features/plugin-kernel/settingsSlots";
import type { SettingsSectionMeta, SlotEntry } from "../../features/plugin-kernel/slots";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { useSlotEntries } from "../../features/plugin-kernel/useSlotEntries";

type Section = SlotEntry<object, SettingsSectionMeta>;

const sections = settingsSections<object, string>();
const ownedBy = (pluginId: string) => (items: readonly Section[]) => items.filter((item) => item.external && item.owner === pluginId);

export function usePluginSectionOwners(): ReadonlySet<string> {
  const entries = useSlotEntries(sections);
  const dormant = useDormantSlots();
  return useMemo(() => {
    const owners = new Set(entries.filter((item) => item.external).map((item) => item.owner));
    for (const owner of dormantSectionOwners(dormant)) owners.add(owner);
    return owners;
  }, [dormant, entries]);
}

export function PluginSettingsSections({ pluginId }: { pluginId: string }) {
  const mine = ownedBy(pluginId)(useSlotEntries(sections));
  const dormant = useDormantSlots();
  const waking = usePluginWaking(pluginId);
  const dormantEntry = dormant.find(
    (entry) => entry.plugin === pluginId && (entry.slots.includes("settings.section/v1") || entry.windows.includes("settings")),
  );
  useEffect(() => {
    if (mine.length === 0 && dormantEntry) {
      void wakePluginClient(pluginId, "settings");
    }
  }, [dormantEntry, mine.length, pluginId]);
  if (mine.length === 0) {
    if (!dormantEntry && !waking) return null;
    return (
      <div className="plugin-detail__sections" data-plugin-sections={pluginId} data-waking="true">
        <Spinner size="sm" />
      </div>
    );
  }
  return (
    <div className="plugin-detail__sections" data-plugin-sections={pluginId}>
      <SlotView slot={sections} select={ownedBy(pluginId)} />
    </div>
  );
}
