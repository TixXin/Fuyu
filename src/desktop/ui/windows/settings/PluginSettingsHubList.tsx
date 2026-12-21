import { useTranslation } from "../../i18n";
import { builtinDisplayName, type StagedMigrationPluginEntry } from "./pluginBuiltinMigration";
import type { InstalledEntry } from "./pluginEntries";
import { PluginLogo } from "./PluginLogo";
import { PluginSearchInput } from "./PluginSearchInput";
import type { PluginHubGroups } from "./pluginSettingsHub";

export function PluginSettingsHubList({ groups, staged = [], selectedId, query, onQuery, onPick }: {
  groups: PluginHubGroups;
  staged?: readonly StagedMigrationPluginEntry[];
  selectedId: string | null;
  query: string;
  onQuery: (next: string) => void;
  onPick: (id: string) => void;
}) {
  const tHost = useTranslation().settings.pluginHost;
  const text = tHost.page;
  const row = (entry: InstalledEntry) => (
    <li key={entry.id}>
      <button
        className="plugin-hub__item"
        type="button"
        data-plugin={entry.id}
        data-dot={entry.status.dot}
        aria-current={entry.id === selectedId ? "true" : undefined}
        onClick={() => onPick(entry.id)}
      >
        <PluginLogo sources={entry.icons} title={entry.title} size="sm" dim={entry.status.dot !== "ok"}>
          <span className={`plugin-icon__dot plugin-icon__dot--${entry.status.dot}`} />
        </PluginLogo>
        <span className="plugin-hub__item-copy">
          <span className="plugin-hub__item-name">{entry.title}</span>
          <span className="plugin-hub__item-state">{entry.status.label ? text.labels[entry.status.label] : text.running}</span>
        </span>
        {entry.setup ? <span className="plugin-badge plugin-badge--setup" data-badge="setup">{text.badges.setup}</span> : null}
      </button>
    </li>
  );
  const stagedRow = (entry: StagedMigrationPluginEntry) => {
    const builtinLabel = builtinDisplayName(entry.builtinId, tHost.builtinNames, entry.title);
    const stateLabel = text.stagedMigration.status(builtinLabel, entry.kind);
    return (
      <li key={entry.id}>
        <button
          className="plugin-hub__item"
          type="button"
          data-plugin={entry.id}
          data-dot="wait"
          aria-current={entry.id === selectedId ? "true" : undefined}
          onClick={() => onPick(entry.id)}
        >
          <PluginLogo sources={entry.icons} title={entry.title} size="sm" dim>
            <span className="plugin-icon__dot plugin-icon__dot--wait" />
          </PluginLogo>
          <span className="plugin-hub__item-copy">
            <span className="plugin-hub__item-name">{entry.title}</span>
            <span className="plugin-hub__item-state" title={stateLabel}>{stateLabel}</span>
          </span>
        </button>
      </li>
    );
  };
  const none = groups.withSettings.length === 0 && groups.without.length === 0 && staged.length === 0;
  return (
    <nav className="plugin-hub__list" aria-label={text.hub.listLabel}>
      <PluginSearchInput query={query} placeholder={text.hub.search} clearLabel={text.clearSearch} onChange={onQuery} />
      {groups.withSettings.length > 0 ? <ul className="plugin-hub__items">{groups.withSettings.map(row)}</ul> : null}
      {groups.without.length > 0 ? (
        <>
          <p className="plugin-hub__group">{text.hub.noSettingsGroup}</p>
          <ul className="plugin-hub__items plugin-hub__items--muted" data-group="no-settings">{groups.without.map(row)}</ul>
        </>
      ) : null}
      {staged.length > 0 ? (
        <>
          <p className="plugin-hub__group">{text.hub.stagedGroup}</p>
          <ul className="plugin-hub__items plugin-hub__items--muted" data-group="staged-migration">{staged.map(stagedRow)}</ul>
        </>
      ) : null}
      {none ? <p className="plugin-hub__none">{text.noMatch(query)}</p> : null}
    </nav>
  );
}
