import type { SettingsLayoutCategory, SettingsLayoutFeatureSwitch } from "@fuyu/plugin-base";

export type SectionKey = "basics" | "features" | "agents" | "extensions" | "other";

export const SECTION_ORDER: readonly SectionKey[] = ["basics", "features", "agents", "extensions", "other"];

export interface CategorySection {
  readonly key: SectionKey;
  readonly items: readonly SettingsLayoutCategory[];
}

export function isTopLevelEntry(category: SettingsLayoutCategory, all: readonly SettingsLayoutCategory[]): boolean {
  if (!category.available || category.hidden || category.parent) return false;
  const owner = all.find((other) => other.tabs?.includes(category.id));
  return !owner || owner.id === category.id;
}

export function groupCategories(categories: readonly SettingsLayoutCategory[]): readonly CategorySection[] {
  const buckets = new Map<SectionKey, SettingsLayoutCategory[]>();
  for (const key of SECTION_ORDER) buckets.set(key, []);

  for (const category of categories) {
    if (category.id === "overview") continue;
    if (!isTopLevelEntry(category, categories)) continue;
    const key: SectionKey = category.group ?? "other";
    buckets.get(key)?.push(category);
  }

  return SECTION_ORDER.map((key) => ({ key, items: buckets.get(key) ?? [] })).filter((section) => section.items.length > 0);
}

export function resolveActiveEntry(activeCategory: string, categories: readonly SettingsLayoutCategory[]): SettingsLayoutCategory | null {
  const current = categories.find((item) => item.id === activeCategory);
  if (!current) return null;
  const tabOwner = categories.find((item) => item.tabs?.includes(activeCategory));
  if (tabOwner) return tabOwner;
  if (current.parent) return resolveActiveEntry(current.parent, categories);
  return current;
}

export function tabsForEntry(entry: SettingsLayoutCategory | null, categories: readonly SettingsLayoutCategory[]): readonly SettingsLayoutCategory[] {
  if (!entry?.tabs || entry.tabs.length <= 1) return [];
  const byId = new Map(categories.map((item) => [item.id, item]));
  return entry.tabs
    .map((id) => byId.get(id))
    .filter((item): item is SettingsLayoutCategory => Boolean(item && item.available));
}

export function siblingsForEntry(entry: SettingsLayoutCategory | null, categories: readonly SettingsLayoutCategory[]): readonly SettingsLayoutCategory[] {
  if (!entry || entry.id === "overview") return [];
  const sectionKey: SectionKey = entry.group ?? "other";
  const sections = groupCategories(categories);
  return sections.find((section) => section.key === sectionKey)?.items ?? [];
}

export function featureStats(switches: readonly SettingsLayoutFeatureSwitch[]): { on: number; total: number } {
  const available = switches.filter((item) => item.available);
  return {
    on: available.filter((item) => item.enabled).length,
    total: available.length,
  };
}

export function nextCursor(current: number, delta: number, length: number): number {
  if (length <= 0) return 0;
  return (current + delta + length) % length;
}
