import { Bot } from "lucide-react";
import type { IslandPageLayoutMeta } from "../../plugin-kernel/layoutPreviewRegistry";
import type { IslandPageMeta } from "../../plugin-kernel/slots";

export const islandPage = {
  id: "agents",
  order: 90,
  shortcutOrder: 1,
  enabled: (features) => features.agents === true,
  layoutPreview: {
    owner: "agents",
    icon: Bot,
    headerDot: false,
    fallback: (settings) => settings.agentStatusEnabled,
  },
} satisfies IslandPageMeta<Readonly<Record<string, unknown>>> & { id: string; order: number; layoutPreview: IslandPageLayoutMeta };
