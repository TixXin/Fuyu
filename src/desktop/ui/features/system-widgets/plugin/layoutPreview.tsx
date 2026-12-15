import { registerCollapsedItemAvailability, registerWidgetAvailability, type LayoutAvailabilityStore } from "../../plugin-kernel/layoutPreviewRegistry";
import { getHasBattery, probeBatteryPresence, subscribeBatteryPresence } from "../batteryPresence";
import { BATTERY_WIDGET } from "./widgets";

const batteryStore: LayoutAvailabilityStore = {
  probe: probeBatteryPresence,
  subscribe: subscribeBatteryPresence,
  available: getHasBattery,
};

registerCollapsedItemAvailability("battery", batteryStore);
registerWidgetAvailability(BATTERY_WIDGET.id, batteryStore);
