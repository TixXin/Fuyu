import { TextSelect } from "lucide-react";
import type { IslandPageMeta } from "../../plugin-kernel/slots";

export const TEXT_ACTIONS_PAGE = "text-actions";

export const islandPage = {
  id: TEXT_ACTIONS_PAGE,
  title: { "zh-CN": "划词", en: "Selection" },
  order: 1020,
  icon: TextSelect,
  headerDot: false,
  onDemand: true,
  shortcutOrder: 1020,
  enabled: () => true,
} satisfies IslandPageMeta<Readonly<Record<string, unknown>>> & { id: string; order: number };
