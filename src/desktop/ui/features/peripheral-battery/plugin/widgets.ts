import { BatteryMedium } from "lucide-react";
import type { BuiltinWidget } from "../../plugin-kernel/widgetCatalog";
import { OWNER } from "./owner.ts";

export const PERIPHERAL_BATTERY_WIDGET: BuiltinWidget = { id: "peripheral-battery", icon: BatteryMedium, owner: OWNER, group: "system", sizes: ["s"], order: 215, label: (t) => t.islandWidgets.widgets.peripherals };

export const islandWidgets: readonly BuiltinWidget[] = [PERIPHERAL_BATTERY_WIDGET];
