import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { LOCALE_CODES, useLocale, useTranslation } from "../../i18n";
import { usePinyin } from "../../lib/pinyin/usePinyin";
import { isMacOS } from "../../lib/platform";
import type {
  SettingsLayoutCategory,
  SettingsLayoutFeatureSwitch,
  SettingsLayoutProps,
  SettingsLayoutSearchHit,
} from "../../features/plugin-kernel/settingsSlots";
import { BUILTIN_CATEGORIES } from "../../features/plugin-kernel/settingsCategories";
import {
  entryOf,
  parentOf,
  SETTINGS_FEATURES,
  settingsCategories,
  type SettingsCategory,
  type SettingsFeature,
} from "./categories";
import { pageLabel, pageTitle as resolvePageTitle } from "./island-first/pageTitle";
import { searchSettingsRows } from "./island-first/search";
import { pageWidthOf } from "./pageWidth";
import { getCachedSearchEntries, loadSearchEntries } from "./searchEntries";
import { visibleSearchEntries, type SettingsSearchEntry } from "./settingsSearch";
import type { FeatureSwitches } from "./useFeatureSwitches";
import { useIslandTopInset } from "./useIslandTopInset";
import type { SettingsWhatsNewView } from "./useSettingsWhatsNew";

const BUILTIN_BY_ID = new Map(BUILTIN_CATEGORIES.map((item) => [item.id, item]));

export function useSettingsLayoutProps({
  activeCategory,
  hidden,
  available,
  whatsNew,
  switches,
  light,
  reducedMotion,
  entering,
  titleAction,
  layoutSwitch,
  windowControls,
  devBar,
  children,
  onSelectCategory,
  onFocusRow,
}: {
  activeCategory: SettingsCategory;
  hidden: ReadonlySet<SettingsCategory>;
  available: (page: SettingsCategory) => boolean;
  whatsNew: SettingsWhatsNewView;
  switches: FeatureSwitches;
  light: boolean;
  reducedMotion: boolean;
  entering: boolean;
  titleAction: ReactNode;
  layoutSwitch: ReactNode;
  windowControls: ReactNode;
  devBar: ReactNode;
  children: ReactNode;
  onSelectCategory: (categoryId: string) => void;
  onFocusRow: (categoryId: string, rowTitle: string) => void;
}): SettingsLayoutProps {
  const t = useTranslation();
  const { locale } = useLocale();
  const [searchEntries, setSearchEntries] = useState<SettingsSearchEntry[] | null>(getCachedSearchEntries);
  const [searchUsed, setSearchUsed] = useState(false);
  const searchUsedRef = useRef(false);
  const pinyin = usePinyin(searchUsed);

  const topInset = useIslandTopInset(searchUsed);
  useEffect(() => {
    if (searchEntries) return;
    let cancelled = false;
    void loadSearchEntries().then((loaded) => {
      if (!cancelled) setSearchEntries(loaded);
    });
    return () => {
      cancelled = true;
    };
  }, [searchEntries]);

  const categories = useMemo<readonly SettingsLayoutCategory[]>(() => {
    return settingsCategories().map((id) => {
      const meta = BUILTIN_BY_ID.get(id);
      const owner = entryOf(id);
      const parent = parentOf(id);
      return {
        id,
        label: resolvePageTitle(t.settings.categories, id),
        ...(owner ? { entryLabel: t.settings.categories.entries[owner] } : {}),
        group: meta && "group" in meta ? meta.group : null,
        ...(parent ? { parent } : {}),
        ...(meta && "tabs" in meta && meta.tabs ? { tabs: meta.tabs } : {}),
        ...(meta && "feature" in meta && meta.feature ? { feature: meta.feature } : {}),
        icon: meta!.icon,
        available: available(id),
        hidden: hidden.has(id),
        pageWidth: pageWidthOf(id),
        unread: whatsNew.unreadPages.has(id),
      };
    });
  }, [available, hidden, t.settings.categories, whatsNew.unreadPages]);

  const featureSwitches = useMemo<readonly SettingsLayoutFeatureSwitch[]>(() => {
    const labelOf = (feature: SettingsFeature): string => {
      if (feature === "agents") return t.settings.categories.entries.agents;
      return t.settings.categories[feature];
    };
    const firstPageOf = (feature: SettingsFeature): SettingsCategory => (feature === "agents" ? "agents" : feature);
    return SETTINGS_FEATURES.map((feature) => ({
      id: feature,
      categoryId: firstPageOf(feature),
      label: labelOf(feature),
      enabled: switches[feature].on,
      available: available(firstPageOf(feature)),
      toggle: (next?: boolean) => switches[feature].set(next ?? !switches[feature].on),
    }));
  }, [available, switches, t.settings.categories]);

  const search = useCallback(
    (query: string): readonly SettingsLayoutSearchHit[] => {
      if (query.trim() === "") return [];
      if (!searchUsedRef.current) {
        searchUsedRef.current = true;
        queueMicrotask(() => setSearchUsed(true));
      }
      if (!searchEntries) return [];
      const visible = visibleSearchEntries(searchEntries, { mac: isMacOS, topInset, hidden }).filter((entry) => available(entry.page));
      return searchSettingsRows(query, visible, locale, LOCALE_CODES, pinyin).map((hit) => ({
        page: hit.page,
        pageLabel: pageLabel(t.settings.categories, hit.page),
        title: hit.title,
        ...(hit.group ? { group: hit.group } : {}),
        ...(hit.description ? { hint: hit.description } : {}),
      }));
    },
    [available, hidden, locale, pinyin, searchEntries, topInset, t.settings.categories],
  );

  const pageTitle = useMemo(() => {
    const owner = entryOf(activeCategory);
    return owner ? t.settings.categories.entries[owner] : t.settings.categories[activeCategory];
  }, [activeCategory, t.settings.categories]);

  const whatsNewProp = useMemo(
    () => ({
      unreadPages: whatsNew.unreadPages as ReadonlySet<string>,
      markAllRead: whatsNew.onDismissAll,
      ...(whatsNew.onReplay ? { replay: whatsNew.onReplay } : {}),
    }),
    [whatsNew.onDismissAll, whatsNew.onReplay, whatsNew.unreadPages],
  );

  const env = useMemo(
    () => ({
      isMacOS,
      locale,
      tone: (light ? "light" : "dark") as "dark" | "light",
      reducedMotion,
      entering,
    }),
    [entering, light, locale, reducedMotion],
  );

  const groupLabels = useMemo<Readonly<Record<string, string>>>(() => ({ ...t.settings.categories.groups }), [t.settings.categories.groups]);

  return useMemo<SettingsLayoutProps>(
    () => ({
      children,
      activeCategory,
      categories,
      groupLabels,
      pageTitle,
      pageWidth: pageWidthOf(activeCategory),
      onSelectCategory,
      onFocusRow,
      search,
      titleAction,
      layoutSwitch,
      windowControls,
      devBar,
      featureSwitches,
      whatsNew: whatsNewProp,
      env,
    }),
    [
      activeCategory,
      categories,
      children,
      devBar,
      env,
      featureSwitches,
      groupLabels,
      layoutSwitch,
      onFocusRow,
      onSelectCategory,
      pageTitle,
      search,
      titleAction,
      whatsNewProp,
      windowControls,
    ],
  );
}
