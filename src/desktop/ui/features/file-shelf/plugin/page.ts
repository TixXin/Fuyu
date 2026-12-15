import { Inbox } from "lucide-react";
import type { IslandPageLayoutMeta } from "../../plugin-kernel/layoutPreviewRegistry";
import type { IslandPageMeta } from "../../plugin-kernel/slots";

export const islandPage = {
  id: "shelf",
  order: 50,
  icon: Inbox,
  headerDot: true,
  shortcutOrder: 6,
  enabled: (features) => features.shelf === true,
  layoutPreview: {
    owner: "file-shelf",
    headerDot: true,
    fallback: (settings) => settings.shelfEnabled,
  },
} satisfies IslandPageMeta<Readonly<Record<string, unknown>>> & { id: string; order: number; layoutPreview: IslandPageLayoutMeta };
