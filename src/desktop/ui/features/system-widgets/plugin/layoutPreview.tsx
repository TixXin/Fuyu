import { registerCollapsedItemAvailability, registerWidgetAvailability, type LayoutAvailabilityStore } from "../../plugin-kernel/layoutPreviewRegistry";
import { getHasBattery, probeBatteryPresence, subscribeBatteryPresence } from "../batteryPresence";
import { OWNER } from "./owner.ts";
import { BATTERY_WIDGET } from "./widgets";

const batteryStore: LayoutAvailabilityStore = {
  owner: OWNER,
  probe: probeBatteryPresence,
  subscribe: subscribeBatteryPresence,
  available: getHasBattery,
};

registerCollapsedItemAvailability("battery", batteryStore);
registerWidgetAvailability(BATTERY_WIDGET.id, batteryStore);
