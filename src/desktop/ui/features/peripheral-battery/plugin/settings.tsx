import { systemAlertRows } from "../../plugin-kernel/settingsSlots";
import { PeripheralBatteryRows } from "../PeripheralBatteryRows";

systemAlertRows.add({
  id: "systemAlerts.peripheralBattery",
  category: "systemAlerts",
  order: 20,
  component: PeripheralBatteryRows,
});
