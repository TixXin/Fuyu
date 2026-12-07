import { useEffect, useRef, useState, type ReactNode } from "react";
import { Check, LayoutGrid } from "lucide-react";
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
import { FeatureCards } from "./FeatureCards";
import { FEATURE_CARDS, ISLAND_HOME, ISLAND_REGIONS, TAB_PAGES, TOP_TABS, alertsOf, cardOf, pagesOf, regionOf, regionPages, tabOf, type FeatureCard, type IslandRegion, type TopTab } from "./groups";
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

export function IslandFirstLayout({ category, hidden, whatsNew, titleAction, entering, motion, settings, switches, available, layoutSwitch, children, onCategoryChange, onSettingsChange }: {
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
  children: ReactNode;
  onCategoryChange: (category: SettingsCategory) => void;
  onSettingsChange: (patch: Partial<IslandSettings>) => void;
}) {
  const s = useTranslation().settings;
  const text = s.islandFirst;
  const root = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const skipSwitch = useSettingsPageSwitch(category, root, panel, motion);
  const [found, setFound] = useState<FoundRow | null>(null);
  useFoundRow(found, category, panel);
  const [home, setHome] = useState<SettingsCategory | null>(null);
  const last = useRef<Partial<Record<TopTab, SettingsCategory>>>({});
  const page = parentOf(category) ?? category;
  const tab: TopTab = home === category ? "features" : tabOf(page);
  useEffect(() => {
    last.current[tabOf(parentOf(category) ?? category)] = category;
  }, [category]);

  const unread = whatsNew?.unreadPages ?? NOTHING;
  const fresh = (pages: readonly SettingsCategory[]) => pages.some((item) => unread.has(item));
  const go = (next: SettingsCategory) => {
    setHome(null);
    onCategoryChange(next);
  };
  const chooseTab = (next: TopTab) => {
    if (next === "features") {
      setHome(category);
      return;
    }
    const target = last.current[next] ?? (next === "island" ? ISLAND_HOME : pagesOf(next).find(available));
    if (target) go(target);
  };
  const firstUnread = TOP_TABS.flatMap((item) => pagesOf(item)).find((item) => unread.has(item) && available(item));
  const cardName = (card: FeatureCard) => (card.feature === "voiceInput" ? text.voiceInput : (s.categories.entries as Record<string, string>)[card.feature] ?? s.categories[card.feature]);
  const child = parentOf(category);
  const back = child ? { label: pageTitle(s.categories, child), title: s.categories.backTo(pageTitle(s.categories, child)), onBack: () => go(child) } : undefined;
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
  } else if (tab === "features" && home === category) {
    body = <FeatureCards settings={settings} switches={switches} available={available} unread={unread} onOpen={go} onChange={onSettingsChange} />;
  } else if (tab === "features") {
    const card = cardOf(page) ?? FEATURE_CARDS[0];
    const alerts = alertsOf(card);
    const cards = FEATURE_CARDS.filter((item) => available(item.pages[0]));
    const items = cards.map((item) => ({ id: item.pages[0], label: cardName(item), icon: CATEGORY_ICONS[item.pages[0]], dim: !switches[item.feature].on }));
    const cardsUnread = new Set<string>(cards.filter((item) => fresh([...item.pages, ...(alertsOf(item) ? [alertsOf(item) as SettingsCategory] : [])])).map((item) => item.pages[0]));
    body = (
      <div className="isf-list">
        <SideNav
          label={text.tabs.features}
          groups={[{ heading: null, items }]}
          active={card.pages[0]}
          unread={cardsUnread}
          top={(
            <button className="isf-side__item isf-side__all" type="button" onClick={() => setHome(category)}>
              <LayoutGrid size={15} strokeWidth={1.9} aria-hidden="true" />
              <span>{text.allFeatures}</span>
            </button>
          )}
          onChange={(id) => go(id as SettingsCategory)}
        />
        <PageDetail
          category={category}
          title={cardName(card)}
          back={back}
          action={titleAction}
          tabs={tabsFor(card.pages, cardName(card))}
          note={alerts && available(alerts) ? (
            <p className="isf-detail__note">
              {text.alertsHint}
              <button type="button" onClick={() => go(alerts)}>{text.openAlerts}</button>
            </p>
          ) : null}
          panel={panel}
        >
          {children}
        </PageDetail>
      </div>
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
            onOpen={(next, title) => {
              skipSwitch();
              go(next);
              setFound({ page: next, title, at: Date.now() });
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
