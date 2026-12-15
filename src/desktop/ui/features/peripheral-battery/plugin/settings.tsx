import { systemAlertRows } from "../../plugin-kernel/settingsSlots";
import { PeripheralBatteryRows } from "../PeripheralBatteryRows";
import { OWNER } from "./owner.ts";

systemAlertRows.add({
  id: "systemAlerts.peripheralBattery",
  category: "systemAlerts",
  order: 20,
  component: PeripheralBatteryRows,
}, OWNER);
