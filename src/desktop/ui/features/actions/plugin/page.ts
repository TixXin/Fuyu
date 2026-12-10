import { Zap } from "lucide-react";
import type { IslandPageMeta } from "../../plugin-kernel/slots";

export const ACTIONS_PAGE = "actions";

export const islandPage = {
  id: ACTIONS_PAGE,
  title: { "zh-CN": "动作", en: "Actions" },
  order: 1030,
  icon: Zap,
  headerDot: false,
  onDemand: true,
  shortcutOrder: 1030,
  enabled: () => true,
} satisfies IslandPageMeta<Readonly<Record<string, unknown>>> & { id: string; order: number };
