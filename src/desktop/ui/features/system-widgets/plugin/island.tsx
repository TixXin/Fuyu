import { defineSlot, type IslandCollapsedMeta } from "../../plugin-kernel/slots";
import { BATTERY_CHIP_WIDTH, BatteryChip } from "../BatteryChip";
import { CLOCK_CHIP_WIDTH, ClockChip } from "../ClockChip";
import { BATTERY_HINT, BATTERY_ITEM, CLOCK_ITEM } from "./islandState";
import { OWNER } from "./owner.ts";

type GaugeContext = { hints: ReadonlySet<string> };
type BarContext = { onOpenPage?: (page: string) => void };

const gaugeSlot = defineSlot<GaugeContext, IslandCollapsedMeta<GaugeContext>>("island.collapsed/v1");
const barSlot = defineSlot<BarContext, IslandCollapsedMeta<BarContext>>("island.collapsed/v1");

gaugeSlot.add({
  id: BATTERY_ITEM,
  order: 74,
  group: "gauges",
  width: BATTERY_CHIP_WIDTH,
  hideable: true,
  label: (t) => t.islandWidgets.widgets.battery,
  shown: ({ hints }) => hints.has(BATTERY_HINT),
  component: BatteryChip,
}, OWNER);

function IslandClockItem({ onOpenPage }: BarContext) {
  return <ClockChip onOpenPage={onOpenPage ? () => onOpenPage("calendar") : undefined} />;
}

barSlot.add({
  id: CLOCK_ITEM,
  order: 16,
  width: CLOCK_CHIP_WIDTH,
  hideable: true,
  label: (t) => t.settings.collapsedItems.item.clock,
  component: IslandClockItem,
}, OWNER);
