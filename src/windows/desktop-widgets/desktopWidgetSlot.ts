import {
  defineSlot,
  type DesktopWidgetSlotMeta,
  type DesktopWidgetSlotProps,
} from "../../features/plugin-kernel/slots.ts";

export const desktopWidgetSlot = defineSlot<DesktopWidgetSlotProps, DesktopWidgetSlotMeta>("desktop.widget/v1");
