import { FUYU_PAGE_ID } from "../../lib/settings/customPanels.ts";
import type { ExpandStartPage } from "../../lib/settings/types";
import type { IslandHoverCardContribution, IslandLineContribution, IslandPopupContribution } from "../../features/plugin-kernel/islandContributions.ts";
import { isPageEnabled, isPageShown, pageShortcutOrder, type IslandFeatures } from "./features.ts";
import type { IslandPage } from "./types";

const ACTIVITY_CARDS = new Set(["agent", "music", "meeting", "timer", "unread"]);

export function activityPage(
  lines: readonly Pick<IslandLineContribution, "page" | "reserve">[],
  hoverCards: readonly (Pick<IslandHoverCardContribution, "category" | "page"> & { id?: string })[],
  features: IslandFeatures,
  popups?: ReadonlyMap<string, Pick<IslandPopupContribution, "page" | "urgent" | "open" | "request">>,
): IslandPage | null {
  const shown = (page: string | undefined): page is IslandPage => page !== undefined && isPageShown(page as IslandPage, features);
  const line = lines.find((entry) => entry.reserve !== true && shown(entry.page));
  if (line) return line.page as IslandPage;
  const card = hoverCards.find(
    (entry) => !entry.id?.startsWith("plugin-surface:") && ACTIVITY_CARDS.has(entry.category) && shown(entry.page),
  );
  if (card) return card.page as IslandPage;
  if (popups) {
    for (const entry of popups.values()) {
      if (entry.request === true && !entry.urgent && !entry.open && shown(entry.page)) return entry.page as IslandPage;
    }
  }
  return null;
}

export function resolveHomePage({
  strategy,
  fixedPage = "",
  activePage = null,
  urgentPage,
  page,
  features,
}: {
  strategy: ExpandStartPage;
  fixedPage?: string;
  activePage?: IslandPage | null;
  urgentPage: IslandPage | null;
  page: IslandPage;
  features: IslandFeatures;
}): IslandPage {
  if (urgentPage && isPageEnabled(urgentPage, features)) return urgentPage;
  if (strategy === "last" && isPageShown(page, features)) return page;
  if (strategy === "fixed" && fixedPage !== "" && isPageShown(fixedPage as IslandPage, features)) return fixedPage as IslandPage;
  if (strategy === "active" && activePage !== null) return activePage;
  if (isPageShown(FUYU_PAGE_ID, features)) return FUYU_PAGE_ID;
  return pageShortcutOrder(features)[0] ?? page;
}
