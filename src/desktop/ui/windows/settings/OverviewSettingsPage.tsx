import { useId, useState } from "react";
import { ArrowUpRight, ChevronRight, Keyboard, Palette, SlidersHorizontal, Sparkles, type LucideIcon } from "lucide-react";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsSwitch } from "../../components/settings/SettingsSwitch";
import { useNoticePause } from "../../lib/notice-pause/useNoticePause";
import type { IslandSettings } from "../../lib/settings/types";
import { useTranslation, type LocaleCode } from "../../i18n";
import type { PlatformFeature } from "../../lib/platform";
import { openOnboardingWindow } from "../onboarding/api";
import { switchBuiltinPlugin } from "../../features/plugin-kernel/builtinSwitches";
import { useBuiltinEnabled } from "../../features/plugin-kernel/useBuiltinPlugins";
import { useSlotEntries } from "../../features/plugin-kernel/useSlotEntries";
import { featureLead, isCategoryAvailable, SETTINGS_FEATURES, type SettingsCategory, type SettingsFeature, type SettingsLink } from "./categories";
import { HomeQuick } from "./home/HomeQuick";
import { HomeRecent } from "./home/HomeRecent";
import { HomeSearch } from "./home/HomeSearch";
import { NoticePauseRow } from "./notice-center/NoticePauseRow";
import { categorySlot, type SettingsPageProps } from "./slots/categorySlot";
import { OverviewStage, type StageFeature } from "./OverviewStage";
import { CATEGORY_ICONS } from "./SettingsSidebar";
import type { FeatureSwitch, FeatureSwitches } from "./useFeatureSwitches";
import "./OverviewSettingsPage.css";

export function OverviewSettingsPage({
  settings,
  locale,
  features,
  unsupported,
  onLocaleChange,
  onSettingsChange,
  onOpenPage,
  onOpenRow,
}: {
  settings: IslandSettings;
  locale: LocaleCode;
  features: FeatureSwitches;
  unsupported: ReadonlySet<PlatformFeature>;
  onLocaleChange: (locale: LocaleCode) => void;
  onSettingsChange: SettingsPageProps["onSettingsChange"];
  onOpenPage: (page: SettingsLink) => void;
  onOpenRow: (page: SettingsCategory, title: string) => void;
}) {
  const t = useTranslation();
  const text = t.settings.overview;
  const [spot, setSpot] = useState<StageFeature | null>(null);
  const [query, setQuery] = useState("");
  const { paused } = useNoticePause();
  useSlotEntries(categorySlot);
  const offered = SETTINGS_FEATURES.filter((feature) => isCategoryAvailable(featureLead(feature), unsupported));
  const timerOn = useBuiltinEnabled("timer");
  const marketOn = useBuiltinEnabled("theme-market");

  const switchedOn = offered.filter((feature) => features[feature].on);
  const onTotal = switchedOn.length + (timerOn ? 1 : 0);
  const allTotal = offered.length + 1;
  const playing: StageFeature[] = [...switchedOn, ...(timerOn ? (["timer"] as const) : []), "messages"];
  const watch = (feature: StageFeature) => ({
    onMouseEnter: () => setSpot(feature),
    onMouseLeave: () => setSpot(null),
    onFocus: () => setSpot(feature),
    onBlur: () => setSpot(null),
  });
  const next: [LucideIcon, string, string, () => void][] = [
    [SlidersHorizontal, text.look, text.lookHint, () => onOpenPage("appearance")],
    ...(marketOn
      ? [[Palette, text.themes, text.themesHint, () => onOpenPage("themeMarket")] as [LucideIcon, string, string, () => void]]
      : []),
    [Keyboard, text.shortcuts, text.shortcutsHint, () => onOpenPage("shortcuts")],
    [Sparkles, text.guide, text.guideHint, openOnboardingWindow],
  ];

  const change = (patch: Partial<IslandSettings>) => onSettingsChange((current) => ({ ...current, ...patch }));
  const search = <HomeSearch query={query} settings={settings} onQueryChange={setQuery} onChange={change} onOpenPage={onOpenPage} onOpenRow={onOpenRow} />;
  if (query.trim() !== "") return <div className="settings-overview" data-search="off">{search}</div>;

  return (
    <div className="settings-overview" data-search="off">
      {search}
      {paused && <SettingsGroup><NoticePauseRow searchable={false} /></SettingsGroup>}
      <HomeQuick settings={settings} locale={locale} onLocaleChange={onLocaleChange} onChange={change} onOpenPage={onOpenPage} />
      <HomeRecent settings={settings} onChange={change} onOpenRow={onOpenRow} />

      <section className="settings-group">
        <div className="settings-group__header">
          <h2 className="settings-group__title">{text.featuresTitle}</h2>
          <span className="settings-overview__count">{text.featuresOn(onTotal, allTotal)}</span>
        </div>
        <OverviewStage settings={settings} spot={spot} playing={playing} />
        <ul className="settings-overview__features">
          {offered.map((feature) => (
            <FeatureCard key={feature} feature={feature} state={features[feature]} watch={watch(feature)} onOpen={() => onOpenPage(featureLead(feature))} />
          ))}
          <TimerCard on={timerOn} watch={watch("timer")} onOpen={() => onOpenPage("timer")} />
          <MessagesCard watch={watch("messages")} onOpen={() => onOpenPage("messagesIm")} />
        </ul>
        <div className="settings-group__footer">
          <p>{text.featuresFooter}</p>
        </div>
      </section>

      <section className="settings-group">
        <div className="settings-group__header">
          <h2 className="settings-group__title">{text.nextTitle}</h2>
        </div>
        <div className="settings-overview__next">
          {next.map(([Icon, title, hint, go]) => (
            <button key={title} className="settings-overview__next-tile" type="button" onClick={go}>
              <span className="settings-overview__next-icon" aria-hidden="true"><Icon size={17} strokeWidth={1.9} /></span>
              <span className="settings-overview__next-text">
                <strong>{title}</strong>
                <span>{hint}</span>
              </span>
              <ArrowUpRight className="settings-overview__next-arrow" size={14} strokeWidth={2} aria-hidden="true" />
            </button>
          ))}
        </div>
      </section>
    </div>
  );
}

type Watch = { onMouseEnter: () => void; onMouseLeave: () => void; onFocus: () => void; onBlur: () => void };

function FeatureCard({ feature, state, watch, onOpen }: { feature: SettingsFeature; state: FeatureSwitch; watch: Watch; onOpen: () => void }) {
  const t = useTranslation();
  const id = useId();
  const page = featureLead(feature);
  const name = feature === "agents" ? t.settings.categories.entries.agents : t.settings.categories[page];
  const Icon = CATEGORY_ICONS[page];
  return (
    <li className={`settings-overview__feature${state.on ? " settings-overview__feature--on" : ""}`} data-feature={feature} {...watch}>
      <span className="settings-overview__feature-icon" aria-hidden="true">
        <Icon size={18} strokeWidth={2} />
      </span>
      <span className="settings-overview__feature-text">
        <label className="settings-overview__feature-name" htmlFor={id}>{name}</label>
        <span className="settings-overview__feature-hint">{t.settings.overview.features[feature]}</span>
      </span>
      <span className="settings-overview__feature-side">
        <SettingsSwitch id={id} checked={state.on} onChange={state.set} />
        {state.on && <OpenLink label={t.settings.overview.open} onClick={onOpen} />}
      </span>
    </li>
  );
}

function TimerCard({ on, watch, onOpen }: { on: boolean; watch: Watch; onOpen: () => void }) {
  const t = useTranslation();
  const id = useId();
  const Icon = CATEGORY_ICONS.timer;
  return (
    <li className={`settings-overview__feature${on ? " settings-overview__feature--on" : ""}`} data-feature="timer" {...watch}>
      <span className="settings-overview__feature-icon" aria-hidden="true">
        <Icon size={18} strokeWidth={2} />
      </span>
      <span className="settings-overview__feature-text">
        <label className="settings-overview__feature-name" htmlFor={id}>{t.settings.categories.timer}</label>
        <span className="settings-overview__feature-hint">{t.settings.overview.features.timer}</span>
      </span>
      <span className="settings-overview__feature-side">
        <SettingsSwitch id={id} checked={on} onChange={(next) => void switchBuiltinPlugin("timer", next)} />
        {on && <OpenLink label={t.settings.overview.open} onClick={onOpen} />}
      </span>
    </li>
  );
}

function MessagesCard({ watch, onOpen }: { watch: Watch; onOpen: () => void }) {
  const t = useTranslation();
  const Icon = CATEGORY_ICONS.messagesIm;
  return (
    <li className="settings-overview__feature settings-overview__feature--on" data-feature="messages" {...watch}>
      <span className="settings-overview__feature-icon" aria-hidden="true">
        <Icon size={18} strokeWidth={2} />
      </span>
      <span className="settings-overview__feature-text">
        <span className="settings-overview__feature-name">{t.settings.categories.messagesIm}</span>
        <span className="settings-overview__feature-hint">{t.settings.overview.features.messages}</span>
      </span>
      <span className="settings-overview__feature-side settings-overview__feature-side--end">
        <OpenLink label={t.settings.overview.messagesAction} onClick={onOpen} />
      </span>
    </li>
  );
}

function OpenLink({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <button className="settings-overview__open" type="button" onClick={onClick}>
      {label}
      <ChevronRight size={13} strokeWidth={2} aria-hidden="true" />
    </button>
  );
}
