import type { Locale } from "./locale.ts";
import type { SectionKey } from "./model.ts";

export interface SpotlightText {
  readonly allSettings: string;
  readonly searchPlaceholder: string;
  readonly clearSearch: string;
  readonly noResults: string;
  readonly searchFooter: string;
  readonly shortcutHint: (isMacOS: boolean) => string;
  readonly pageBadge: string;
  readonly featuresTitle: string;
  readonly featuresOn: (on: number, total: number) => string;
  readonly openFeature: (label: string) => string;
  readonly collapseFeatures: string;
  readonly expandFeatures: string;
  readonly groups: Record<SectionKey, string>;
  readonly unreadBadge: string;
  readonly markAllRead: string;
  readonly backToGrid: string;
  readonly backToParent: (label: string) => string;
  readonly switchGroup: string;
  readonly pagesCount: (count: number) => string;
  readonly tabsCount: (count: number) => string;
}

const ZH: SpotlightText = {
  allSettings: "全部设置",
  searchPlaceholder: "搜索设置项、页面或快捷键…",
  clearSearch: "清空搜索",
  noResults: "没有找到匹配的设置项或页面",
  searchFooter: "↑↓ 选择 · ↵ 打开 · Esc 关闭",
  shortcutHint: (isMacOS) => (isMacOS ? "⌘K" : "Ctrl K"),
  pageBadge: "页面",
  featuresTitle: "快捷功能开关",
  featuresOn: (on, total) => `已开 ${on} / ${total}`,
  openFeature: (label) => `打开${label}设置`,
  collapseFeatures: "收起开关",
  expandFeatures: "展开开关",
  groups: {
    basics: "基础",
    features: "功能",
    agents: "AI Agent",
    extensions: "扩展",
    other: "更多",
  },
  unreadBadge: "NEW",
  markAllRead: "全部标为已读",
  backToGrid: "返回设置总览",
  backToParent: (label) => `返回${label}`,
  switchGroup: "切换分组",
  pagesCount: (count) => `${count} 项`,
  tabsCount: (count) => `${count} 个分页`,
};

const EN: SpotlightText = {
  allSettings: "All settings",
  searchPlaceholder: "Search settings, pages, or shortcuts…",
  clearSearch: "Clear search",
  noResults: "No matching settings or pages",
  searchFooter: "↑↓ Select · ↵ Open · Esc Close",
  shortcutHint: (isMacOS) => (isMacOS ? "⌘K" : "Ctrl K"),
  pageBadge: "Page",
  featuresTitle: "Quick feature switches",
  featuresOn: (on, total) => `${on} / ${total} on`,
  openFeature: (label) => `Open ${label} settings`,
  collapseFeatures: "Hide switches",
  expandFeatures: "Show switches",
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
  backToParent: (label) => `Back to ${label}`,
  switchGroup: "Switch group",
  pagesCount: (count) => `${count} pages`,
  tabsCount: (count) => `${count} tabs`,
};

export function textFor(locale: Locale): SpotlightText {
  return locale === "zh-CN" ? ZH : EN;
}
