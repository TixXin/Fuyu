import { Music } from "lucide-react";
import type { IslandPageLayoutMeta } from "../../plugin-kernel/layoutPreviewRegistry";
import type { IslandPageMeta } from "../../plugin-kernel/slots";

export const islandPage = {
  id: "music",
  order: 30,
  icon: Music,
  headerDot: true,
  shortcutOrder: 3,
  enabled: (features) => features.music === true,
  layoutPreview: {
    owner: "music",
    headerDot: true,
    platform: "music",
    fallback: (settings) => settings.musicEnabled,
  },
} satisfies IslandPageMeta<Readonly<Record<string, unknown>>> & { id: string; order: number; layoutPreview: IslandPageLayoutMeta };
