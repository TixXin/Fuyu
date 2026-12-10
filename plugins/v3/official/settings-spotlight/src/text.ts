import type { Locale } from "./locale.ts";
import type { SectionKey } from "./model.ts";

export interface SpotlightText {
  readonly allSettings: string;
  readonly searchPlaceholder: string;
  readonly clearSearch: string;
  readonly noResults: string;
  readonly featuresTitle: string;
  readonly featuresOn: (on: number, total: number) => string;
  readonly groups: Record<SectionKey, string>;
  readonly unreadBadge: string;
  readonly markAllRead: string;
  readonly backToGrid: string;
  readonly pagesCount: (count: number) => string;
}

const ZH: SpotlightText = {
  allSettings: "全部设置",
  searchPlaceholder: "搜索任意设置项、快捷键或功能…",
  clearSearch: "清空搜索",
  noResults: "没有找到匹配的设置项",
  featuresTitle: "快捷功能开关",
  featuresOn: (on, total) => `已开 ${on} / ${total}`,
  groups: {
    basics: "基础",
    features: "功能",
    agents: "AI Agent",
    extensions: "扩展",
    other: "其他",
  },
  unreadBadge: "NEW",
  markAllRead: "全部标为已读",
  backToGrid: "返回设置总览",
  pagesCount: (count) => `${count} 项`,
};

const EN: SpotlightText = {
  allSettings: "All settings",
  searchPlaceholder: "Search settings, shortcuts, or features…",
  clearSearch: "Clear search",
  noResults: "No matching settings found",
  featuresTitle: "Quick feature switches",
  featuresOn: (on, total) => `${on} / ${total} on`,
  groups: {
    basics: "Basics",
    features: "Features",
    agents: "AI Agent",
    extensions: "Extensions",
    other: "More",
  },
  unreadBadge: "NEW",
  markAllRead: "Mark all read",
  backToGrid: "Back to all settings",
  pagesCount: (count) => `${count} pages`,
};

export function textFor(locale: Locale): SpotlightText {
  return locale === "zh-CN" ? ZH : EN;
}
