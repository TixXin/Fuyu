import { useEffect, useRef, useState, type ReactNode } from "react";
import { Check } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { isMacOS } from "../../../lib/platform";
import type { IslandSettings } from "../../../lib/settings/types";
import { parentOf, type SettingsCategory } from "../categories";
import { DevBar } from "../DevBar";
import { CATEGORY_ICONS } from "../SettingsSidebar";
import type { FeatureSwitches } from "../useFeatureSwitches";
import { useFoundRow, type FoundRow } from "../useFoundRow";
import { useSettingsPageSwitch, type SettingsSwitchMotion } from "../useSettingsPageSwitch";
import type { SettingsWhatsNewView } from "../useSettingsWhatsNew";
import { WindowControls } from "../WindowControls";
import { FeaturesPane } from "./FeaturesPane";
import { FEATURE_CARDS, ISLAND_HOME, ISLAND_REGIONS, TAB_PAGES, TOP_TABS, pagesOf, regionOf, regionPages, tabOf, type IslandRegion, type TopTab } from "./groups";
import { IslandMap } from "./IslandMap";
import { listGroups } from "./navGroups";
import { PageDetail } from "./PageDetail";
import { PageTabs } from "./PageTabs";
import { pageTitle } from "./pageTitle";
import { SearchBox } from "./SearchBox";
import { SideNav } from "./SideNav";
import "../LayoutEditor.css";
import "../SettingsMac.css";
import "./IslandFirstLayout.css";

const NOTHING: ReadonlySet<SettingsCategory> = new Set();

export function IslandFirstLayout({ category, hidden, whatsNew, titleAction, entering, motion, settings, switches, available, layoutSwitch, found, children, onCategoryChange, onRowOpen, onSettingsChange }: {
  category: SettingsCategory;
  hidden: ReadonlySet<SettingsCategory>;
  whatsNew?: SettingsWhatsNewView;
  titleAction?: ReactNode;
  entering?: boolean;
  motion: SettingsSwitchMotion;
  settings: IslandSettings;
  switches: FeatureSwitches;
  available: (page: SettingsCategory) => boolean;
  layoutSwitch: ReactNode;
  found: FoundRow | null;
  children: ReactNode;
  onCategoryChange: (category: SettingsCategory) => void;
  onRowOpen: (page: SettingsCategory, title: string) => void;
  onSettingsChange: (patch: Partial<IslandSettings>) => void;
}) {
  const s = useTranslation().settings;
  const text = s.islandFirst;
  const root = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  useSettingsPageSwitch(category, root, panel, motion, found);
  useFoundRow(found, category, panel);
  const [overviewAt, setOverviewAt] = useState<SettingsCategory | null>(null);
  const featuresOverview = overviewAt === category;
  const last = useRef<Partial<Record<TopTab, SettingsCategory>>>({});
  const parent = pagesOf(tabOf(category)).includes(category) ? null : parentOf(category);
  const page = parent ?? category;
  const tab: TopTab = featuresOverview ? "features" : tabOf(page);
  useEffect(() => {
    last.current[tabOf(page)] = category;
  }, [category, page]);

  const unread = whatsNew?.unreadPages ?? NOTHING;
  const fresh = (pages: readonly SettingsCategory[]) => pages.some((item) => unread.has(item));
  const go = (next: SettingsCategory) => {
    setOverviewAt(null);
    onCategoryChange(next);
  };
  const chooseTab = (next: TopTab) => {
    setOverviewAt(null);
    if (next === "features") {
      const fallback = FEATURE_CARDS.find((card) => available(card.pages[0]) && switches[card.feature].on)?.pages[0]
        ?? FEATURE_CARDS.find((card) => available(card.pages[0]))?.pages[0];
      const target = last.current.features ?? fallback;
      if (target) go(target);
      return;
    }
    const target = last.current[next] ?? (next === "island" ? ISLAND_HOME : pagesOf(next).find(available));
    if (target) go(target);
  };
  const firstUnread = TOP_TABS.flatMap((item) => pagesOf(item)).find((item) => unread.has(item) && available(item));
  const back = parent ? { label: pageTitle(s.categories, parent), title: s.categories.backTo(pageTitle(s.categories, parent)), onBack: () => go(parent) } : undefined;
  const tabsFor = (pages: readonly SettingsCategory[], label: string) => (
    <PageTabs tabs={pages.filter(available).map((item) => ({ id: item, label: pageTitle(s.categories, item) }))} active={page} label={label} unread={unread} onChange={go} />
  );

  let body: ReactNode;
  if (tab === "island") {
    const region = regionOf(page) ?? "bar";
    const regionsUnread = new Set<IslandRegion>(ISLAND_REGIONS.filter((item) => fresh(item.pages)).map((item) => item.id));
    body = (
      <div className="isf-island">
        <IslandMap settings={settings} region={region} unread={regionsUnread} onRegion={(next) => next !== region && go(regionPages(next).find(available) ?? ISLAND_HOME)} />
        <PageDetail category={category} title={text.regions[region]} hint={text.regionHints[region]} back={back} action={titleAction} tabs={tabsFor(regionPages(region), text.regions[region])} panel={panel}>
          {children}
        </PageDetail>
      </div>
    );
  } else if (tab === "features") {
    body = (
      <FeaturesPane
        category={category}
        page={page}
        overview={featuresOverview}
        back={back}
        titleAction={titleAction}
        tabs={tabsFor}
        panel={panel}
        settings={settings}
        switches={switches}
        available={available}
        unread={unread}
        onSelectFeature={go}
        onShowOverview={() => setOverviewAt(category)}
        onChangeSettings={onSettingsChange}
      >
        {children}
      </FeaturesPane>
    );
  } else {
    const pages = TAB_PAGES[tab].filter(available);
    body = (
      <div className="isf-list">
        <SideNav
          label={text.pagesOf(text.tabs[tab])}
          groups={listGroups(pages, s.categories, (item) => CATEGORY_ICONS[item], (item) => hidden.has(item))}
          active={page}
          unread={unread}
          onChange={(id) => go(id as SettingsCategory)}
        />
        <PageDetail category={category} title={pageTitle(s.categories, category)} back={back} action={titleAction} panel={panel}>
          {children}
        </PageDetail>
      </div>
    );
  }

  return (
    <div className={`isf${entering ? " isf--enter" : ""}`} ref={root} data-tauri-drag-region>
      {!isMacOS && <WindowControls style="windows" />}
      <header className="isf-bar" data-tauri-drag-region>
        <nav className="isf-bar__tabs" aria-label={s.title} data-tauri-drag-region>
          {TOP_TABS.map((item) => (
            <button key={item} className={`isf-bar__tab${tab === item ? " isf-bar__tab--active" : ""}`} type="button" data-top-tab={item} aria-current={tab === item ? "page" : undefined} onClick={() => chooseTab(item)}>
              {text.tabs[item]}
              {fresh(pagesOf(item)) ? <span className="isf-bar__dot" aria-label={s.categories.whatsNew.badge} /> : null}
            </button>
          ))}
        </nav>
        <div className="isf-bar__tools" data-tauri-drag-region>
          {whatsNew && whatsNew.unreadCount > 0 && firstUnread ? (
            <span className="isf-bar__new">
              <button type="button" title={s.categories.whatsNew.label} onClick={() => go(firstUnread)}>
                <span className="settings-tabs__new">{s.categories.whatsNew.badge}</span>
                {whatsNew.unreadCount}
              </button>
              <button type="button" title={s.categories.whatsNew.markAllRead} aria-label={s.categories.whatsNew.markAllRead} onClick={whatsNew.onDismissAll}>
                <Check size={12} strokeWidth={2.2} aria-hidden="true" />
              </button>
            </span>
          ) : null}
          <SearchBox
            available={available}
            hidden={hidden}
            onOpen={(next, title) => {
              setOverviewAt(null);
              onRowOpen(next, title);
            }}
          />
          {layoutSwitch}
        </div>
      </header>
      <div className="isf-body">{body}</div>
      <DevBar onReplayWhatsNew={whatsNew?.onReplay} />
    </div>
  );
}
