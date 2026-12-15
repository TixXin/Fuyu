import { clamp } from "../../utils/number.ts";
import { FUYU_PAGE_ID } from "../../lib/settings/customPanels.ts";
import { MIN_PAGE_PANEL_HEIGHT, pagePanelSize, widestPanelWidth } from "../../lib/settings/pageSizes.ts";
import { DEFAULT_MAX_PANEL_HEIGHT, MAX_MAX_PANEL_HEIGHT } from "../../lib/settings/settingsLimits.ts";
import type { IslandSettings, PanelPageSize } from "../../lib/settings/types";

type SizeDefaults = Pick<IslandSettings, "panelWidth" | "maxPanelHeight">;
type SizeSettings = SizeDefaults & Pick<IslandSettings, "pageSizes" | "sharePageSize">;

const PAGE_DEFAULT_HEIGHTS: Readonly<Record<string, number>> = {
  agents: 427,
  clipboard: 508,
  todo: 381,
  calendar: 395,
  "@fuyu/github-issues": 412,
  "@fuyu/system-monitor": 410,
  "@fuyu/stock": 382,
};

export function defaultPageSize(defaults: SizeDefaults, page?: string): PanelPageSize {
  const extra = page && Object.prototype.hasOwnProperty.call(PAGE_DEFAULT_HEIGHTS, page)
    ? PAGE_DEFAULT_HEIGHTS[page] - DEFAULT_MAX_PANEL_HEIGHT
    : 0;
  return {
    width: defaults.panelWidth,
    height: extra === 0 ? defaults.maxPanelHeight : clamp(defaults.maxPanelHeight + extra, MIN_PAGE_PANEL_HEIGHT, MAX_MAX_PANEL_HEIGHT),
  };
}

export function pageSizeKey(settings: Pick<IslandSettings, "sharePageSize">, page: string) {
  return settings.sharePageSize ? FUYU_PAGE_ID : page;
}

export function islandPageSize(settings: SizeSettings, page: string): PanelPageSize {
  const key = pageSizeKey(settings, page);
  return pagePanelSize(settings.pageSizes, key, defaultPageSize(settings, key));
}

export function panelSizeForSettings(settings: SizeSettings): PanelPageSize {
  return settings.sharePageSize ? islandPageSize(settings, FUYU_PAGE_ID) : defaultPageSize(settings);
}

export function widestPageWidth(settings: SizeSettings): number {
  if (settings.sharePageSize) return islandPageSize(settings, FUYU_PAGE_ID).width;
  return widestPanelWidth(settings.pageSizes, settings.panelWidth);
}
