import { useMemo } from "react";
import { useIslandContributed } from "../../features/plugin-kernel/useIslandContributions";
import type { IslandSettings } from "../../lib/settings/types";
import type { IslandFeatures } from "./features";
import { activityPage, resolveHomePage } from "./homePage";
import type { IslandPage } from "./types";

export function useHomePage(settings: IslandSettings, urgentPage: IslandPage | null, page: IslandPage, features: IslandFeatures): IslandPage {
  const lines = useIslandContributed((state) => state.lines);
  const hoverCards = useIslandContributed((state) => state.hoverCards);
  const popups = useIslandContributed((state) => state.popups);
  const active = settings.expandStartPage === "active";
  const activePage = useMemo(() => (active ? activityPage(lines, hoverCards, features, popups) : null), [active, features, hoverCards, lines, popups]);
  return resolveHomePage({ strategy: settings.expandStartPage, fixedPage: settings.expandStartPageId, activePage, urgentPage, page, features });
}
