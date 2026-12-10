import { Search } from "lucide-react";
import type { IslandPageMeta } from "../../plugin-kernel/slots";

export const SEARCH_PAGE = "search";

export const islandPage = {
  id: SEARCH_PAGE,
  title: { "zh-CN": "统一搜索", en: "Search" },
  order: 1000,
  icon: Search,
  headerDot: false,
  onDemand: true,
  shortcutOrder: 1000,
  enabled: () => true,
} satisfies IslandPageMeta<Readonly<Record<string, unknown>>> & { id: string; order: number };
