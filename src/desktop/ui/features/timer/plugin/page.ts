import { Timer } from "lucide-react";
import type { IslandPageLayoutMeta } from "../../plugin-kernel/layoutPreviewRegistry";
import type { IslandPageMeta } from "../../plugin-kernel/slots";

export const islandPage = {
  id: "timer",
  order: 70,
  icon: Timer,
  headerDot: true,
  shortcutOrder: 8,
  enabled: (features) => features.timer === true,
  layoutPreview: {
    owner: "timer",
    headerDot: true,
  },
} satisfies IslandPageMeta<Readonly<Record<string, unknown>>> & { id: string; order: number; layoutPreview: IslandPageLayoutMeta };
