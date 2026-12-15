import type { ReactNode } from "react";
import type { WidgetSizesOf } from "../../lib/settings/customPanels.ts";
import type { IslandSettings } from "../../lib/settings/types.ts";
import type { ShortcutTakenBy } from "../../lib/shortcut/conflicts.ts";
import type { SettingsCategory, SettingsGroup } from "./settingsCategories.ts";
import type { SlotTitle } from "./slotTitle.ts";
import { defineSlot, type SettingsSectionMeta, type SlotHandle, type SlotIcon } from "./slots.ts";

export interface SettingsRunnerProps {
  settings: IslandSettings;
}

export interface ShortcutsSectionProps {
  settings: IslandSettings;
  onSettingsChange(settings: IslandSettings): void;
  onOpenPage(page: string): void;
  takenBy: ShortcutTakenBy;
  refreshPlugins(): void;
}

export function settingsSections<Props extends object, Category extends string>(): SlotHandle<Props, SettingsSectionMeta<Category>> {
  return defineSlot<Props, SettingsSectionMeta<Category>>("settings.section/v1");
}

export interface IslandItemStyleProps {
  settings: IslandSettings;
  onSettingsChange(settings: IslandSettings): void;
}

export const ISLAND_ITEM_STYLE_PREFIX = "islandLayout.item.";

export function islandItemStyleId(item: string, part?: string): string {
  return `${ISLAND_ITEM_STYLE_PREFIX}${item}${part ? `#${part}` : ""}`;
}

export function islandItemStyleMatches(id: string, item: string): boolean {
  if (!id.startsWith(ISLAND_ITEM_STYLE_PREFIX)) return false;
  const key = id.slice(ISLAND_ITEM_STYLE_PREFIX.length).split("#")[0];
  return key === item || (key.endsWith(":") && item.startsWith(key));
}

export interface IslandPlacementLinkProps {
  item: string;
  title?: string;
}

export interface SettingsLayoutSize {
  readonly width: number;
  readonly height: number;
}

export interface SettingsLayoutMeta {
  readonly title?: SlotTitle;
  readonly description?: SlotTitle;
  readonly defaultSize?: SettingsLayoutSize;
  readonly initialCategory?: string;
}

export interface SettingsLayoutCategory {
  readonly id: string;
  readonly label: string;
  readonly entryLabel?: string;
  readonly group: SettingsGroup | null;
  readonly parent?: string;
  readonly tabs?: readonly string[];
  readonly feature?: string;
  readonly icon: SlotIcon;
  readonly available: boolean;
  readonly hidden: boolean;
  readonly pageWidth: "standard" | "wide";
  readonly unread: boolean;
}

export interface SettingsLayoutSearchHit {
  readonly page: string;
  readonly pageLabel: string;
  readonly title: string;
  readonly group?: string;
  readonly hint?: string;
}

export interface SettingsLayoutFeatureSwitch {
  readonly id: string;
  readonly categoryId: string;
  readonly label: string;
  readonly enabled: boolean;
  readonly available: boolean;
  toggle(next?: boolean): void;
}

export interface SettingsLayoutProps {
  readonly children: ReactNode;
  readonly activeCategory: string;
  readonly categories: readonly SettingsLayoutCategory[];
  readonly groupLabels: Readonly<Record<string, string>>;
  readonly pageTitle: string;
  readonly pageWidth: "standard" | "wide";
  readonly onSelectCategory: (categoryId: string) => void;
  readonly onFocusRow: (categoryId: string, rowTitle: string) => void;
  readonly search: (query: string) => readonly SettingsLayoutSearchHit[];
  readonly titleAction: ReactNode;
  readonly layoutSwitch: ReactNode;
  readonly windowControls: ReactNode;
  readonly devBar: ReactNode;
  readonly featureSwitches: readonly SettingsLayoutFeatureSwitch[];
  readonly whatsNew: {
    readonly unreadPages: ReadonlySet<string>;
    readonly markAllRead: () => void;
    readonly replay?: () => void;
  };
  readonly env: {
    readonly isMacOS: boolean;
    readonly locale: string;
    readonly tone: "dark" | "light";
    readonly reducedMotion: boolean;
    readonly entering: boolean;
  };
}

export const settingsRunners = defineSlot<SettingsRunnerProps>("settings.runner/v1");
export const settingsLayouts = defineSlot<SettingsLayoutProps, SettingsLayoutMeta>("settings.layout/v1");
export const shortcutSections = settingsSections<ShortcutsSectionProps, "shortcuts" | "shortcutsIsland">();
export interface NoticeSourceProps {
  settings: IslandSettings;
  onSettingsChange(settings: IslandSettings): void;
  onShowPage(page: SettingsCategory): void;
}

export interface SystemAlertRowProps {
  settings: IslandSettings;
  onSettingsChange?: (settings: IslandSettings) => void;
  widgetSizesOf?: WidgetSizesOf;
}

export const noticeSources = settingsSections<NoticeSourceProps, "noticeCenter">();
export const islandItemStyles = settingsSections<IslandItemStyleProps, "islandLayout">();
export const islandPlacementLinks = settingsSections<IslandPlacementLinkProps, "islandPlacementLink">();
export const shortcutReferences = settingsSections<ShortcutsSectionProps, "shortcutsReference">();
export const systemAlertRows = settingsSections<SystemAlertRowProps, "systemAlerts">();
export const desktopFormRows = settingsSections<object, "desktopForms">();
