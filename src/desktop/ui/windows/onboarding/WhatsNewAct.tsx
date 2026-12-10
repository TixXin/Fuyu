import { useMemo, useState } from "react";
import { History } from "lucide-react";
import { JellyfishMark } from "../../components/jellyfish/JellyfishMark";
import { useLocale, useTranslation } from "../../i18n";
import type { IslandSettings } from "../../lib/settings/types";
import type { SettingsFocusSection } from "../settings/storage";
import { ActHeading } from "./ActHeading";
import type { DirectorSceneId } from "./directorScenes";
import { IslandFormsPicker } from "./IslandFormsPicker";
import { parseReleaseShowcase } from "./releaseShowcase";
import { SideDockSplitCard } from "./SideDockSplitCard";
import { useReleaseGuideData } from "./useReleaseGuideData";
import { spanTouches } from "./whatsNewSpan";
import { THEME_ICONS, WhatsNewSections } from "./WhatsNewSections";
import { WhatsNewSettingsList } from "./WhatsNewSettingsList";
import "./WhatsNewAct.css";

const plainVersion = (version: string) => version.replace(/^v/i, "");

export function WhatsNewNotesAct({
  fromVersion,
  onLeaveForSettings,
  onDemoScene,
}: {
  fromVersion: string | null;
  onLeaveForSettings: (section?: SettingsFocusSection) => void;
  onDemoScene?: (scene: DirectorSceneId) => void;
}) {
  const { locale } = useLocale();
  const text = useTranslation().onboarding.whatsNew;
  const release = useReleaseGuideData(locale, fromVersion);
  const [selectedTab, setSelectedTab] = useState<string>("all");

  const groups = useMemo(
    () => release.releases.map((entry) => ({
      version: entry.version,
      date: entry.date,
      sections: parseReleaseShowcase(entry.lines, text.autoGroups).map((section) => ({ ...section, id: `${entry.version}:${section.id}` })),
    })).filter((group) => group.sections.length > 0),
    [release.releases, text.autoGroups],
  );
  const multi = groups.length > 1;
  const sections = useMemo(() => groups.flatMap((group) => group.sections), [groups]);
  const totalItems = sections.reduce((sum, section) => sum + section.items.length, 0);
  const tabs = multi
    ? groups.map((group) => ({ id: group.version, label: `v${plainVersion(group.version)}`, Icon: null, count: group.sections.reduce((sum, section) => sum + section.items.length, 0) }))
    : sections.map((section) => ({ id: section.id, label: section.heading, Icon: THEME_ICONS[section.theme], count: section.items.length }));
  const activeTab = tabs.some((tab) => tab.id === selectedTab) ? selectedTab : "all";
  const visibleGroups = multi && activeTab !== "all" ? groups.filter((group) => group.version === activeTab) : groups;
  const visibleSections = !multi && activeTab !== "all" ? sections.filter((section) => section.id === activeTab) : sections;

  return (
    <>
      <div className="whats-new__hero">
        <div className="whats-new__emblem" aria-hidden="true">
          <JellyfishMark mood="idle" height={44} lively />
        </div>
        <div className="whats-new__hero-body">
          <div className="whats-new__meta">
            {release.version && <span className="whats-new__pill">v{plainVersion(release.version)}</span>}
            {fromVersion && release.version && (
              <span className="whats-new__chip">{text.upgradedFrom(fromVersion, release.version)}</span>
            )}
            {!multi && release.date && <span className="whats-new__chip">{text.releasedAt(release.date)}</span>}
            {totalItems > 0 && (
              <span className="whats-new__chip">{multi ? text.spanStats(groups.length, totalItems) : text.stats(sections.length, totalItems)}</span>
            )}
          </div>
          <h1 className="whats-new__title">{text.title(release.version)}</h1>
          <p className="whats-new__lead">{multi ? text.spanLead : text.lead}</p>
        </div>
      </div>

      {release.loading ? (
        <div className="whats-new__empty-box">
          <p className="whats-new__empty">{text.loading}</p>
        </div>
      ) : sections.length === 0 ? (
        <div className="whats-new__empty-box">
          <p className="whats-new__empty">{text.empty}</p>
        </div>
      ) : (
        <>
          {tabs.length > 1 && (
            <div className="whats-new__tabs" role="tablist" aria-label={text.tabsLabel}>
              {[{ id: "all", label: multi ? text.allVersions : text.allHighlights, Icon: null, count: totalItems }, ...tabs].map(({ id, label, Icon, count }) => (
                <button
                  key={id}
                  type="button"
                  role="tab"
                  aria-selected={activeTab === id}
                  data-whats-new-tab={id}
                  className={activeTab === id ? "whats-new__tab whats-new__tab--active" : "whats-new__tab"}
                  onClick={() => setSelectedTab(id)}
                >
                  {Icon && <Icon size={12} aria-hidden="true" />}
                  <span>{label}</span>
                  <span className="whats-new__tab-count">{count}</span>
                </button>
              ))}
            </div>
          )}

          <div className="whats-new__sections">
            {multi ? (
              visibleGroups.map((group) => (
                <div key={group.version} className="whats-new__release" data-whats-new-release={group.version}>
                  <h2 className="whats-new__release-head">
                    <span className="whats-new__release-version">v{plainVersion(group.version)}</span>
                    {group.date && <span className="whats-new__release-date">{text.releasedAt(group.date)}</span>}
                  </h2>
                  <WhatsNewSections sections={group.sections} onDemoScene={onDemoScene} />
                </div>
              ))
            ) : (
              <WhatsNewSections sections={visibleSections} onDemoScene={onDemoScene} />
            )}
          </div>
        </>
      )}

      <div className="whats-new__footer">
        <button className="onboarding-release__link" type="button" onClick={() => onLeaveForSettings("updates")}>
          <History size={14} aria-hidden="true" />
          {text.openHistory}
        </button>
        <span className="whats-new__next-hint">
          {release.newSettings.length > 0 ? text.nextSettingsHint(release.newSettings.length) : text.nextFormsHint}
        </span>
      </div>
    </>
  );
}

export function WhatsNewFormsAct({
  fromVersion,
  settings,
  onSettingsChange,
  onUserInteract,
  onLeaveForSettings,
  onWingsPreview,
}: {
  fromVersion: string | null;
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
  onUserInteract?: () => void;
  onLeaveForSettings?: (section?: SettingsFocusSection) => void;
  onWingsPreview?: (open: boolean) => void;
}) {
  const { locale } = useLocale();
  const text = useTranslation().onboarding.whatsNew;
  const release = useReleaseGuideData(locale, fromVersion);
  const touches = useMemo(() => spanTouches(release.releases.flatMap((entry) => entry.lines)), [release.releases]);
  if (release.loading) return <p className="whats-new__empty">{text.loading}</p>;
  const hasSettings = release.newSettings.length > 0;
  const showForms = !hasSettings || touches.forms;
  const showWings = !hasSettings || touches.wings;
  return (
    <>
      {hasSettings ? (
        <>
          <ActHeading title={text.settingsTitle} lead={text.settingsLead(fromVersion)} />
          <WhatsNewSettingsList items={release.newSettings} onOpenSettings={onLeaveForSettings ? () => onLeaveForSettings() : undefined} />
          {(showForms || showWings) && <p className="whats-new-settings__try">{text.tryChanged}</p>}
        </>
      ) : (
        <ActHeading title={text.formsTitle} lead={text.formsLead} />
      )}
      {showForms && <IslandFormsPicker settings={settings} onSettingsChange={onSettingsChange} onUserInteract={onUserInteract} />}
      {showWings && (
        <SideDockSplitCard
          onUserInteract={onUserInteract}
          onOpenSettings={onLeaveForSettings ? () => onLeaveForSettings("sideDocks") : undefined}
          onWingsPreview={onWingsPreview}
        />
      )}
    </>
  );
}
