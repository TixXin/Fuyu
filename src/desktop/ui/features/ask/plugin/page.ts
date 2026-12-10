import { MessageCircleQuestion } from "lucide-react";
import type { IslandPageMeta } from "../../plugin-kernel/slots";

export const ASK_PAGE = "ask";

export const islandPage = {
  id: ASK_PAGE,
  title: { "zh-CN": "快问", en: "Quick ask" },
  order: 1010,
  icon: MessageCircleQuestion,
  headerDot: false,
  onDemand: true,
  shortcutOrder: 1010,
  enabled: () => true,
} satisfies IslandPageMeta<Readonly<Record<string, unknown>>> & { id: string; order: number };
