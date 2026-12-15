import type { PlatformFeature } from "../../lib/platform.ts";
import { pageHasWord, searchWords } from "./settingsSearch.ts";
import { BUILTIN_CATEGORIES, categorySlot, type SettingsCategory, type SettingsLink, type SettingsEntry, type SettingsFeature, type SettingsGroup, type TabbedCategory, type TabLead } from "./slots/categorySlot.ts";

export type { SettingsCategory, SettingsLink, SettingsEntry, SettingsFeature, SettingsGroup, TabbedCategory, TabLead };

type Category = ReturnType<typeof categorySlot.items>[number];
type Categories = readonly Category[];

export interface SettingsGroupRow {
  label: SettingsGroup | null;
  categories: SettingsCategory[];
}

export const DEFAULT_SETTINGS_CATEGORY: SettingsCategory = "overview";

const NullPage = () => null;

function shellCategories(items: Categories = categorySlot.items()): Categories {
  if (items.length === 0) return items;
  const present = new Set<string>(items.map((item) => item.id));
  const extras: Category[] = [];
  BUILTIN_CATEGORIES.forEach((builtin, index) => {
    if (present.has(builtin.id) || (!("feature" in builtin) && !("plugin" in builtin))) return;
    extras.push({
      ...builtin,
      id: builtin.id,
      owner: "builtin",
      order: index - BUILTIN_CATEGORIES.length,
      component: NullPage,
    } as unknown as Category);
  });
  if (extras.length === 0) return items;
  return [...items, ...extras].sort((left, right) => (left.order ?? 0) - (right.order ?? 0));
}

const registered = (): Categories => shellCategories();
const idOf = (item: Category) => item.id as SettingsCategory;
const find = (category: string) => registered().find((item) => item.id === category);
const entryIn = (category: SettingsCategory, items: Categories) => items.find((item) => item.tabs?.includes(category));

export function settingsCategories(items = registered()): SettingsCategory[] {
  return items.map(idOf);
}

export function entryOf(category: SettingsCategory): SettingsEntry | null {
  const entry = entryIn(category, registered());
  return entry ? (entry.id as SettingsEntry) : null;
}

export function parentOf(category: SettingsCategory): SettingsCategory | null {
  const parent = find(category)?.parent;
  return parent ? (parent as SettingsCategory) : null;
}

export function subPagesOf(item: SettingsCategory, items = registered()): SettingsCategory[] {
  return items.filter((other) => other.parent === item).map(idOf);
}

export function sidebarItemOf(category: SettingsCategory): SettingsCategory {
  const parent = parentOf(category);
  return entryOf(category) ?? (parent ? sidebarItemOf(parent) : category);
}

export function isEntry(item: SettingsCategory): item is SettingsEntry {
  return find(item)?.tabs !== undefined;
}

export function entryTabs(entry: SettingsEntry): readonly TabbedCategory[] {
  const items = registered();
  const known = new Set<string>(items.map(idOf));
  return (find(entry)?.tabs ?? []).filter((tab) => known.has(tab)) as readonly TabbedCategory[];
}

export function entryPages(item: SettingsCategory): readonly SettingsCategory[] {
  return isEntry(item) ? entryTabs(item) : [item];
}

export function tabLeadOf(page: SettingsCategory): SettingsCategory {
  return (find(page)?.tabOf as SettingsCategory | undefined) ?? page;
}

export function pagesUnderTab(lead: SettingsCategory, items = registered()): SettingsCategory[] {
  return items.filter((item) => item.id === lead || item.tabOf === lead).map(idOf);
}

const MERGED_GROUPS: Partial<Record<SettingsGroup, SettingsGroup>> = { agents: "extensions" };

export function settingsGroups(items = registered()): SettingsGroupRow[] {
  const groups: SettingsGroupRow[] = [];
  for (const item of items) {
    const id = idOf(item);
    if (item.parent) continue;
    const entry = entryIn(id, items);
    if (entry && entry.id !== id) continue;
    const label = item.group ? MERGED_GROUPS[item.group] ?? item.group : null;
    const last = groups[groups.length - 1];
    const group = label === null ? (last?.label === null ? last : undefined) : groups.find((other) => other.label === label);
    if (group) group.categories.push(id);
    else groups.push({ label, categories: [id] });
  }
  return groups;
}

export function featureOf(category: SettingsCategory): SettingsFeature | undefined {
  return find(category)?.feature as SettingsFeature | undefined;
}

export function pluginOf(category: SettingsCategory): string | undefined {
  return find(category)?.plugin;
}

export function pagesOfFeaturesOff(
  on: Readonly<Record<SettingsFeature, boolean>>,
  items = registered(),
  isPluginEnabled?: (id: string) => boolean,
): ReadonlySet<SettingsCategory> {
  const off = (feature: string | undefined) => feature !== undefined && feature in on && !on[feature as SettingsFeature];
  const pluginOff = (plugin: string | undefined) => plugin !== undefined && isPluginEnabled !== undefined && !isPluginEnabled(plugin);
  return new Set(items.filter((item) => off(item.feature) || pluginOff(item.plugin)).map(idOf));
}

export function isCategoryAvailable(category: SettingsCategory, unsupported: ReadonlySet<PlatformFeature>, mac = false): boolean {
  const item = find(category);
  return item !== undefined && (item.available?.({ unsupported, mac }) ?? true);
}

export function searchCategories(query: string, describe: (category: SettingsCategory) => string): SettingsCategory[] {
  const categories = settingsCategories();
  const words = searchWords(query);
  if (words.length === 0) return categories;
  return categories.filter((category) => {
    const text = describe(category);
    return words.every((word) => pageHasWord(text, word));
  });
}

export function settingsCategoryFor(name: string): SettingsCategory | null {
  const item = find(name) ?? registered().find((other) => other.aliases?.includes(name));
  return item ? idOf(item) : null;
}

export const SETTINGS_FEATURES: readonly SettingsFeature[] = [...new Set(BUILTIN_CATEGORIES.flatMap((item) => ("feature" in item ? [item.feature] : [])))];

const builtinPages = (feature: SettingsFeature): readonly SettingsCategory[] => BUILTIN_CATEGORIES.filter((item) => "feature" in item && item.feature === feature).map((item) => item.id);

export const featureLead = (feature: SettingsFeature): SettingsCategory => {
  const pages = FEATURE_PAGES[feature];
  return pages.find((page) => "group" in (BUILTIN_CATEGORIES.find((item) => item.id === page) ?? {})) ?? pages[0];
};

export const FEATURE_PAGES = Object.fromEntries(SETTINGS_FEATURES.map((feature) => [feature, builtinPages(feature)])) as Readonly<Record<SettingsFeature, readonly SettingsCategory[]>>;
