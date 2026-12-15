import { ClipboardList } from "lucide-react";
import type { IslandPageLayoutMeta } from "../../plugin-kernel/layoutPreviewRegistry";
import type { IslandPageMeta } from "../../plugin-kernel/slots";

export const islandPage = {
  id: "clipboard",
  order: 40,
  icon: ClipboardList,
  headerDot: true,
  shortcutOrder: 5,
  enabled: (features) => features.clipboard === true,
  layoutPreview: {
    owner: "clipboard",
    headerDot: true,
    platform: "clipboard",
  },
} satisfies IslandPageMeta<Readonly<Record<string, unknown>>> & { id: string; order: number; layoutPreview: IslandPageLayoutMeta };
