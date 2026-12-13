import {
  defineSlot,
  windowSlots,
  type DesktopWidgetSlotMeta,
  type DesktopWidgetSlotProps,
  type IslandWidgetMeta,
  type IslandWidgetProps,
} from "../../features/plugin-kernel/slots.ts";

export const desktopWidgetSlot = defineSlot<DesktopWidgetSlotProps, DesktopWidgetSlotMeta>("desktop.widget/v1");
export const desktopIslandWidgetSlot = defineSlot<IslandWidgetProps, IslandWidgetMeta>(
  "island.widget/v1",
  windowSlots("desktop"),
);
