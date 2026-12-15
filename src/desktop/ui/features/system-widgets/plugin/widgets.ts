import { Activity, BatteryFull, Cpu, LayoutGrid } from "lucide-react";
import type { BuiltinWidget } from "../../plugin-kernel/widgetCatalog";
import { OWNER } from "./owner.ts";

export const SYSTEM_STATUS_WIDGET: BuiltinWidget = { id: "system-status", icon: Cpu, owner: OWNER, group: "system", sizes: ["s", "m"], order: 210, label: (t) => t.islandWidgets.widgets.systemStatus };
export const BATTERY_WIDGET: BuiltinWidget = { id: "battery", icon: BatteryFull, owner: OWNER, group: "system", sizes: ["s", "m"], order: 211, label: (t) => t.islandWidgets.widgets.battery };
export const NETWORK_WIDGET: BuiltinWidget = { id: "network", icon: Activity, owner: OWNER, group: "system", sizes: ["s"], order: 212, label: (t) => t.islandWidgets.widgets.network };
export const LAUNCHER_WIDGET: BuiltinWidget = { id: "launcher", icon: LayoutGrid, owner: OWNER, group: "system", sizes: ["s", "m"], order: 213, label: (t) => t.islandWidgets.widgets.launcher };

export const islandWidgets: readonly BuiltinWidget[] = [SYSTEM_STATUS_WIDGET, BATTERY_WIDGET, NETWORK_WIDGET, LAUNCHER_WIDGET];
