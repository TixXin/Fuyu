import { useId, useState, type ReactNode } from "react";
import { ChevronRight } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { SettingsSwitch } from "../../../components/settings/SettingsSwitch";
import { switchBuiltinPlugin } from "../../../features/plugin-kernel/builtinSwitches";
import { useBuiltinEnabled } from "../../../features/plugin-kernel/useBuiltinPlugins";
import type { IslandSettings } from "../../../lib/settings/types";
import type { SettingsCategory } from "../categories";
import { CATEGORY_ICONS } from "../SettingsSidebar";
import type { FeatureSwitches } from "../useFeatureSwitches";
import { FEATURE_CARDS, alertsOf, type FeatureCard } from "./groups";
import { QuickRow } from "./QuickRow";
import { quickItemsOn } from "./quickSettings";
import "./FeatureCards.css";

type Filter = "all" | "on" | "off";

type CardProps = {
  page: SettingsCategory;
  featureTone: string;
  name: string;
  hint: string;
  on?: boolean;
  fresh: boolean;
  action: string;
  onSwitch?: (on: boolean) => void;
  onOpen: () => void;
  rows?: ReactNode[];
};

function Card({ page, featureTone, name, hint, on, fresh, action, onSwitch, onOpen, rows = [] }: CardProps) {
  const id = useId();
  const t = useTranslation().settings;
  const Icon = CATEGORY_ICONS[page];
  const off = on === false;
  return (
    <article
      className={`isf-card${off ? " isf-card--off" : ""}`}
      data-feature-page={page}
      data-feature={featureTone}
      onClick={(event) => {
        if ((event.target as HTMLElement).closest("button, input, label, select, a")) return;
        onOpen();
      }}
    >
      <header className="isf-card__head">
        <span className="isf-card__icon" aria-hidden="true"><Icon size={18} strokeWidth={1.9} /></span>
        <span className="isf-card__text">
          <button className="isf-card__title-btn" type="button" onClick={onOpen}>
            <span className="isf-card__name">
              {name}
              {fresh ? <span className="settings-tabs__new">{t.categories.whatsNew.badge}</span> : null}
            </span>
          </button>
          <span className="isf-card__summary">{hint}</span>
        </span>
        {onSwitch && <SettingsSwitch id={id} checked={Boolean(on)} onChange={onSwitch} />}
      </header>
      {!off && rows.length > 0 ? <div className="isf-card__rows">{rows}</div> : null}
      <footer className="isf-card__foot">
        <button className="isf-card__open" type="button" onClick={onOpen}>
          {action}
          <ChevronRight size={13} strokeWidth={2} aria-hidden="true" />
        </button>
      </footer>
    </article>
  );
}

export function FeatureCards({ settings, switches, available, unread, onOpen, onChange }: {
  settings: IslandSettings;
  switches: FeatureSwitches;
  available: (page: SettingsCategory) => boolean;
  unread: ReadonlySet<SettingsCategory>;
  onOpen: (page: SettingsCategory) => void;
  onChange: (patch: Partial<IslandSettings>) => void;
}) {
  const t = useTranslation().settings;
  const text = t.islandFirst;
  const [filter, setFilter] = useState<Filter>("all");
  const timerOn = useBuiltinEnabled("timer");
  const cards = FEATURE_CARDS.filter((card) => available(card.pages[0]));
  const agents = available("agents");
  const fresh = (pages: readonly SettingsCategory[]) => pages.some((page) => unread.has(page));
  const name = (card: FeatureCard) => (card.feature === "voiceInput" ? text.voiceInput : (t.categories.entries as Record<string, string>)[card.feature] ?? t.categories[card.feature]);
  const onCount = cards.filter((card) => switches[card.feature].on).length + (agents && switches.agents.on ? 1 : 0) + (timerOn ? 1 : 0);
  const totalCount = cards.length + (agents ? 1 : 0) + 1;
  const offCount = totalCount - onCount;
  const matches = (isOn: boolean | undefined) => {
    if (filter === "all") return true;
    if (filter === "on") return isOn !== false;
    return isOn === false;
  };
  const visibleCore = cards.filter((card) => matches(switches[card.feature].on));
  const showAgents = agents && matches(switches.agents.on);
  const showTimer = matches(timerOn);
  const showMessages = matches(undefined);
  const hasOther = showAgents || showTimer || showMessages;

  return (
    <div className="editor-panel isf-cards" data-page-width="wide">
      <header className="isf-cards__head">
        <div>
          <h1 className="settings-page__title">{text.featuresTitle}</h1>
          <p>{text.featuresHint}</p>
        </div>
        <div className="isf-cards__filters" role="group" aria-label={text.featuresTitle}>
          {(
            [
              ["all", `${text.featureFilters.all} ${totalCount + 1}`],
              ["on", `${text.featureFilters.on} ${onCount}`],
              ["off", `${text.featureFilters.off} ${offCount}`],
            ] as const
          ).map(([id, label]) => (
            <button
              key={id}
              className="isf-cards__filter"
              type="button"
              aria-pressed={filter === id}
              onClick={() => setFilter(id)}
            >
              {label}
            </button>
          ))}
        </div>
      </header>

      {visibleCore.length > 0 && (
        <section className="isf-cards__section">
          <h2 className="isf-cards__section-title">{text.featureGroups.core}</h2>
          <div className="isf-cards__grid">
            {visibleCore.map((card) => {
              const alerts = alertsOf(card);
              return (
                <Card
                  key={card.feature}
                  page={card.pages[0]}
                  featureTone={card.feature}
                  name={name(card)}
                  hint={t.overview.features[card.feature]}
                  on={switches[card.feature].on}
                  fresh={fresh([...card.pages, ...(alerts ? [alerts] : [])])}
                  action={text.open}
                  onSwitch={(next) => switches[card.feature].set(next)}
                  onOpen={() => onOpen(card.pages[0])}
                  rows={quickItemsOn(card.pages).slice(0, 2).map((item) => <QuickRow key={item.key} item={item} settings={settings} onChange={onChange} />)}
                />
              );
            })}
          </div>
        </section>
      )}

      {hasOther && (
        <section className="isf-cards__section">
          <h2 className="isf-cards__section-title">{text.featureGroups.other}</h2>
          <div className="isf-cards__grid">
            {showAgents && (
              <Card
                page="agents"
                featureTone="agents"
                name={t.categories.entries.agents}
                hint={t.overview.features.agents}
                on={switches.agents.on}
                fresh={fresh(["agents"])}
                action={text.open}
                onSwitch={(next) => switches.agents.set(next)}
                onOpen={() => onOpen("agents")}
              />
            )}
            {showTimer && (
              <Card
                page="timerAlerts"
                featureTone="behaviorAlerts"
                name={t.categories.entries.behaviorAlerts}
                hint={t.overview.features.behaviorAlerts}
                on={timerOn}
                fresh={fresh(["timerAlerts", "behaviorAlerts"])}
                action={text.open}
                onSwitch={(next) => void switchBuiltinPlugin("timer", next)}
                onOpen={() => onOpen("timerAlerts")}
              />
            )}
            {showMessages && (
              <Card
                page="messagesIm"
                featureTone="messages"
                name={t.categories.messages}
                hint={t.overview.features.messages}
                fresh={fresh(["messagesIm", "messages"])}
                action={t.overview.messagesAction}
                onOpen={() => onOpen("messagesIm")}
              />
            )}
          </div>
        </section>
      )}
    </div>
  );
}
