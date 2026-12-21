import { ChevronLeft, Info } from "lucide-react";
import { useTranslation } from "../../i18n";
import type { SettingsCategory } from "./categories";
import { OfficialMark } from "./OfficialMark";
import {
  builtinDisplayName,
  openBuiltinMigrationSettings,
  type StagedMigrationPluginEntry,
} from "./pluginBuiltinMigration";
import { PluginLogo } from "./PluginLogo";

export function PluginStagedMigrationList({
  entries,
  onOpenPage,
}: {
  entries: readonly StagedMigrationPluginEntry[];
  onOpenPage?: (page: SettingsCategory) => void;
}) {
  const tHost = useTranslation().settings.pluginHost;
  const copy = tHost.page.stagedMigration;
  if (entries.length === 0) return null;
  const heading = entries.every((entry) => entry.kind === "ready") ? copy.heading : copy.headingActive;
  return (
    <section className="plugin-staged-section" data-staged-migrations>
      <h3 className="plugin-page__heading">{heading}</h3>
      <div className="plugin-card plugin-staged-list">
        {entries.map((entry) => {
          const builtinLabel = builtinDisplayName(entry.builtinId, tHost.builtinNames, entry.title);
          const canManage = Boolean(entry.settingsPage && onOpenPage);
          return (
            <div
              key={entry.id}
              className="plugin-staged-row"
              data-staged-plugin={entry.id}
              data-staged-builtin={entry.builtinId}
            >
              <PluginLogo sources={entry.icons} title={entry.title} size="sm" dim />
              <div className="plugin-staged-row__main">
                <div className="plugin-row__line plugin-row__line--wrap">
                  <span className="plugin-staged-row__name">{entry.title}</span>
                  {entry.official ? <OfficialMark /> : null}
                  <span className="plugin-row__version">v{entry.version}</span>
                </div>
                <span className="plugin-staged-row__status">{copy.status(builtinLabel, entry.kind)}</span>
              </div>
              {canManage ? (
                <button
                  className="plugin-btn plugin-btn--sm"
                  type="button"
                  data-action="manage-staged-builtin"
                  title={copy.manageTitle(builtinLabel)}
                  onClick={() => openBuiltinMigrationSettings(entry.builtinId, onOpenPage)}
                >
                  {copy.manage}
                </button>
              ) : null}
            </div>
          );
        })}
      </div>
    </section>
  );
}

export function PluginSettingsHubStagedDetail({
  entry,
  onBack,
  onOpenPage,
}: {
  entry: StagedMigrationPluginEntry;
  onBack: () => void;
  onOpenPage?: (page: SettingsCategory) => void;
}) {
  const tHost = useTranslation().settings.pluginHost;
  const text = tHost.page;
  const copy = text.stagedMigration;
  const builtinLabel = builtinDisplayName(entry.builtinId, tHost.builtinNames, entry.title);
  const meta = [`v${entry.version}`, entry.description].filter(Boolean).join(" · ");
  const canManage = Boolean(entry.settingsPage && onOpenPage);
  return (
    <section className="plugin-hub__detail" aria-label={entry.title} data-plugin={entry.id}>
      <button className="plugin-hub__back" type="button" onClick={onBack}>
        <ChevronLeft size={14} strokeWidth={2.2} aria-hidden="true" />
        {text.hub.back}
      </button>
      <header className="plugin-hub__head">
        <PluginLogo sources={entry.icons} title={entry.title} dim>
          <span className="plugin-icon__dot plugin-icon__dot--wait" />
        </PluginLogo>
        <div className="plugin-hub__title">
          <h3>{entry.title}</h3>
          {meta ? <p title={meta}>{meta}</p> : null}
        </div>
      </header>
      <div className="plugin-callout plugin-callout--info plugin-staged-callout" data-hub-staged={entry.builtinId}>
        <Info size={15} strokeWidth={2.2} aria-hidden="true" />
        <div className="plugin-staged-callout__body">
          <b>{copy.status(builtinLabel, entry.kind)}</b>
          <p>{copy.detailNote(builtinLabel, entry.kind)}</p>
          {canManage ? (
            <button
              className="plugin-btn plugin-btn--sm plugin-btn--primary"
              type="button"
              data-action="manage-staged-builtin"
              title={copy.manageTitle(builtinLabel)}
              onClick={() => openBuiltinMigrationSettings(entry.builtinId, onOpenPage)}
            >
              {copy.manage}
            </button>
          ) : null}
        </div>
      </div>
    </section>
  );
}
