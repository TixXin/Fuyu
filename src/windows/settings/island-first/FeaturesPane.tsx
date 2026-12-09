import { useId, type ReactNode, type RefObject } from "react";
import { Bell, ChevronRight, LayoutGrid } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { SettingsSwitch } from "../../../components/settings/SettingsSwitch";
import { switchBuiltinPlugin } from "../../../features/plugin-kernel/builtinSwitches";
import { useBuiltinEnabled } from "../../../features/plugin-kernel/useBuiltinPlugins";
import type { IslandSettings } from "../../../lib/settings/types";
import type { SettingsCategory } from "../categories";
import { CATEGORY_ICONS } from "../SettingsSidebar";
import type { FeatureSwitches } from "../useFeatureSwitches";
import { FeatureCards } from "./FeatureCards";
import { FEATURE_CARDS, alertsOf, cardOf, type FeatureCard } from "./groups";
import { PageDetail } from "./PageDetail";
import "./FeaturesPane.css";

function MiniSwitch({ checked, label, onChange }: { checked: boolean; label: string; onChange: (next: boolean) => void }) {
  return (
    <label className="isf-mini-switch">
      <input
        type="checkbox"
        role="switch"
        aria-label={label}
        checked={checked}
        onChange={(event) => onChange(event.currentTarget.checked)}
      />
      <span className="isf-mini-switch__track" aria-hidden="true" />
    </label>
  );
}

export function FeaturesPane({
  category,
  page,
  overview,
  back,
  titleAction,
  tabs,
  panel,
  settings,
  switches,
  available,
  unread,
  children,
  onSelectFeature,
  onShowOverview,
  onChangeSettings,
}: {
  category: SettingsCategory;
  page: SettingsCategory;
  overview: boolean;
  back?: { label: string; title: string; onBack: () => void };
  titleAction?: ReactNode;
  tabs: (pages: readonly SettingsCategory[], label: string) => ReactNode;
  panel: RefObject<HTMLDivElement | null>;
  settings: IslandSettings;
  switches: FeatureSwitches;
  available: (page: SettingsCategory) => boolean;
  unread: ReadonlySet<SettingsCategory>;
  children: ReactNode;
  onSelectFeature: (page: SettingsCategory) => void;
  onShowOverview: () => void;
  onChangeSettings: (patch: Partial<IslandSettings>) => void;
}) {
  const s = useTranslation().settings;
  const text = s.islandFirst;
  const switchId = useId();
  const timerOn = useBuiltinEnabled("timer");
  const cards = FEATURE_CARDS.filter((item) => available(item.pages[0]));
  const card = cardOf(page) ?? cards[0] ?? FEATURE_CARDS[0];
  const alerts = alertsOf(card);
  const hasAgents = available("agents");
  const fresh = (pages: readonly SettingsCategory[]) => pages.some((item) => unread.has(item));
  const cardName = (item: FeatureCard) => (item.feature === "voiceInput" ? text.voiceInput : (s.categories.entries as Record<string, string>)[item.feature] ?? s.categories[item.feature]);
  const enabledCount = cards.filter((item) => switches[item.feature].on).length + (hasAgents && switches.agents.on ? 1 : 0) + (timerOn ? 1 : 0);
  const totalCount = cards.length + (hasAgents ? 1 : 0) + 1;
  const activeFeatureOn = switches[card.feature].on;

  const detailAction = (
    <>
      {alerts && available(alerts) ? (
        <button className="isf-feature-alerts" type="button" onClick={() => onSelectFeature(alerts)}>
          <Bell size={13} strokeWidth={2} aria-hidden="true" />
          <span>{text.openAlerts}</span>
        </button>
      ) : null}
      {titleAction}
      <div className="isf-feature-switch">
        <label className="isf-feature-switch__label" htmlFor={switchId}>
          {activeFeatureOn ? text.featureEnabled : text.featureDisabled}
        </label>
        <SettingsSwitch id={switchId} checked={activeFeatureOn} onChange={(next) => switches[card.feature].set(next)} />
      </div>
    </>
  );

  return (
    <div className="isf-list isf-features">
      <nav className="isf-side isf-feature-nav" aria-label={text.tabs.features}>
        <button
          className={`isf-side__item isf-side__all${overview ? " isf-side__item--active" : ""}`}
          type="button"
          aria-current={overview ? "page" : undefined}
          onClick={onShowOverview}
        >
          <LayoutGrid size={15} strokeWidth={1.9} aria-hidden="true" />
          <span>{text.allFeatures}</span>
          <span className="isf-feature-nav__count">{enabledCount}/{totalCount}</span>
        </button>

        <div className="isf-side__group">
          <p className="isf-side__heading">{text.featureGroups.core}</p>
          {cards.map((item) => {
            const target = item.pages[0];
            const Icon = CATEGORY_ICONS[target];
            const on = switches[item.feature].on;
            const active = !overview && card.feature === item.feature;
            const isUnread = fresh([...item.pages, ...(alertsOf(item) ? [alertsOf(item) as SettingsCategory] : [])]);
            const name = cardName(item);
            return (
              <div
                key={item.feature}
                className={`isf-feature-nav__row${active ? " isf-feature-nav__row--active" : ""}${on ? "" : " isf-feature-nav__row--off"}`}
                data-feature={item.feature}
              >
                <button
                  className={`isf-side__item isf-feature-nav__btn${active ? " isf-side__item--active" : ""}${on ? "" : " isf-side__item--dim"}`}
                  type="button"
                  data-page={target}
                  aria-current={active ? "page" : undefined}
                  onClick={() => onSelectFeature(target)}
                >
                  <span className="isf-feature-nav__icon" aria-hidden="true">
                    <Icon size={14} strokeWidth={1.9} />
                  </span>
                  <span>{name}</span>
                  {isUnread ? <span className="settings-tabs__new">{s.categories.whatsNew.badge}</span> : null}
                </button>
                <MiniSwitch checked={on} label={text.toggleFeature(name)} onChange={(next) => switches[item.feature].set(next)} />
              </div>
            );
          })}
        </div>

        <div className="isf-side__group isf-feature-nav__other">
          <p className="isf-side__heading">{text.featureGroups.other}</p>
          {hasAgents && (() => {
            const Icon = CATEGORY_ICONS.agents;
            const on = switches.agents.on;
            const name = s.categories.entries.agents;
            return (
              <div className={`isf-feature-nav__row${on ? "" : " isf-feature-nav__row--off"}`} data-feature="agents">
                <button
                  className={`isf-side__item isf-feature-nav__btn${on ? "" : " isf-side__item--dim"}`}
                  type="button"
                  data-page="agents"
                  onClick={() => onSelectFeature("agents")}
                >
                  <span className="isf-feature-nav__icon" aria-hidden="true">
                    <Icon size={14} strokeWidth={1.9} />
                  </span>
                  <span>{name}</span>
                  {unread.has("agents") ? <span className="settings-tabs__new">{s.categories.whatsNew.badge}</span> : null}
                </button>
                <MiniSwitch checked={on} label={text.toggleFeature(name)} onChange={(next) => switches.agents.set(next)} />
              </div>
            );
          })()}
          {(() => {
            const Icon = CATEGORY_ICONS.timerAlerts;
            const name = s.categories.entries.behaviorAlerts;
            return (
              <div className={`isf-feature-nav__row${timerOn ? "" : " isf-feature-nav__row--off"}`} data-feature="behaviorAlerts">
                <button
                  className={`isf-side__item isf-feature-nav__btn${timerOn ? "" : " isf-side__item--dim"}`}
                  type="button"
                  data-page="timerAlerts"
                  onClick={() => onSelectFeature("timerAlerts")}
                >
                  <span className="isf-feature-nav__icon" aria-hidden="true">
                    <Icon size={14} strokeWidth={1.9} />
                  </span>
                  <span>{name}</span>
                  {fresh(["timerAlerts", "behaviorAlerts"]) ? <span className="settings-tabs__new">{s.categories.whatsNew.badge}</span> : null}
                </button>
                <MiniSwitch checked={timerOn} label={text.toggleFeature(name)} onChange={(next) => void switchBuiltinPlugin("timer", next)} />
              </div>
            );
          })()}
          {(() => {
            const Icon = CATEGORY_ICONS.messagesIm;
            return (
              <div className="isf-feature-nav__row" data-feature="messages">
                <button
                  className="isf-side__item isf-feature-nav__btn"
                  type="button"
                  data-page="messagesIm"
                  onClick={() => onSelectFeature("messagesIm")}
                >
                  <span className="isf-feature-nav__icon" aria-hidden="true">
                    <Icon size={14} strokeWidth={1.9} />
                  </span>
                  <span>{s.categories.messages}</span>
                  {fresh(["messagesIm", "messages"]) ? <span className="settings-tabs__new">{s.categories.whatsNew.badge}</span> : null}
                </button>
                <ChevronRight className="isf-feature-nav__go" size={13} strokeWidth={2} aria-hidden="true" />
              </div>
            );
          })()}
        </div>
      </nav>

      {overview ? (
        <FeatureCards
          settings={settings}
          switches={switches}
          available={available}
          unread={unread}
          onOpen={onSelectFeature}
          onChange={onChangeSettings}
        />
      ) : (
        <PageDetail
          category={category}
          title={cardName(card)}
          back={back}
          action={detailAction}
          tabs={tabs(card.pages, cardName(card))}
          panel={panel}
        >
          {children}
        </PageDetail>
      )}
    </div>
  );
}
