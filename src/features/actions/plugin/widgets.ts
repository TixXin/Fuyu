import { Zap } from "lucide-react";
import type { BuiltinWidget } from "../../plugin-kernel/widgetCatalog";
import { OWNER } from "./owner.ts";

export const ACTIONS_WIDGET: BuiltinWidget = { id: "actions", icon: Zap, owner: OWNER, group: "actions", sizes: ["s", "m", "l", "w"], order: 240, label: (t) => t.islandWidgets.groups.actions };

export const islandWidgets: readonly BuiltinWidget[] = [ACTIONS_WIDGET];
