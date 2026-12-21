import { useState } from "react";
import { LoaderCircle } from "lucide-react";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { setBuiltinPluginEnabled } from "../../features/plugin-kernel/api";
import { useBuiltinPlugins } from "../../features/plugin-kernel/useBuiltinPlugins";
import type { SettingsCategory } from "./categories";
import type { RowAction } from "./InstalledPluginRow";
import { installedEntries, type InstalledEntry } from "./pluginEntries";
import { PluginGrantPrompt } from "./PluginGrantPrompt";
import { grantNeeds, missingGrantCounts } from "./pluginGrantNeeds";
import { marketClient, restartPlugin } from "./pluginMarketActions";
import { noteOfKind } from "./pluginRowStatus";
import { usePluginGrants } from "./usePluginGrants";
import { requestMarketView, requestPluginDetail, type PluginDetailTab } from "./pluginPageHandoff";
import { SafeBanner } from "./PluginPageBanners";
import { usePluginSectionOwners } from "./PluginSettingsSections";
import { PluginDisableConfirmModal } from "./PluginDisableConfirmModal";
import { builtinDisplayName, matchesStagedMigration, stagedBuiltinMigrations } from "./pluginBuiltinMigration";
import { findPluginDependents, hasPluginDependents, type PluginDependents } from "./pluginDependents";
import { PluginSettingsHubDetail } from "./PluginSettingsHubDetail";
import { PluginSettingsHubList } from "./PluginSettingsHubList";
import { PluginSettingsHubStagedDetail } from "./PluginStagedMigrationList";
import { pluginHubGroups, pluginHubSelection } from "./pluginSettingsHub";
import { usePluginHostEnabled, usePluginHostStatus, type PluginHostConnector, type PluginHostView } from "./usePluginHostStatus";
import { usePluginMarketCatalog } from "./usePluginMarketCatalog";
import "./PluginPage.css";
import "./InstalledPlugins.css";
import "./PluginDetailModal.css";
import "./PluginSettingsHub.css";

const OFF_VIEW: PluginHostView = { connection: "closed", plugins: [], host: null, memory: null, safeMode: null };
const LOADING_VIEW: PluginHostView = { ...OFF_VIEW, connection: "connecting", plugins: null };

type OpenPage = (page: SettingsCategory) => void;

export function PluginSettingsHubView({ view, hostOff = false, onOpenPage }: { view: PluginHostView; hostOff?: boolean; onOpenPage?: OpenPage }) {
  const tHost = useTranslation().settings.pluginHost;
  const text = tHost.page;
  const { locale } = useLocale();
  const errorText = useErrorText();
  const builtins = useBuiltinPlugins();
  const live = !hostOff && view.connection === "open";
  const catalog = usePluginMarketCatalog(live);
  const sectionOwners = usePluginSectionOwners();
  const grantsOf = usePluginGrants(live);
  const [grantFor, setGrantFor] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState<string | null>(null);
  const [showDetail, setShowDetail] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [disablePrompt, setDisablePrompt] = useState<{ entry: InstalledEntry; dependents: PluginDependents } | null>(null);
  const builtinIds = new Set(builtins?.map((item) => item.id) ?? []);
  const entries = installedEntries(hostOff ? [] : view.plugins, builtinIds, catalog.snapshot, { live, runtime: "ready", builtins, hosted: hostOff ? null : view.plugins, missingGrants: missingGrantCounts(hostOff ? null : view.plugins, grantsOf) }, locale, sectionOwners);
  const hostedPluginIds = new Set((hostOff ? [] : view.plugins ?? []).map((item) => item.id));
  const stagedEntries = hostOff ? [] : stagedBuiltinMigrations(catalog.snapshot, hostedPluginIds, locale);
  const shownStaged = stagedEntries.filter((item) => matchesStagedMigration(item, builtinDisplayName(item.builtinId, tHost.builtinNames, item.title), query));
  const selectedId = picked && (entries.some((entry) => entry.id === picked) || stagedEntries.some((entry) => entry.id === picked))
    ? picked
    : pluginHubSelection(entries, null) ?? stagedEntries[0]?.id ?? null;
  const selected = entries.find((entry) => entry.id === selectedId) ?? null;
  const selectedStaged = selected ? null : stagedEntries.find((entry) => entry.id === selectedId) ?? null;

  const grantEntry = grantFor && grantsOf ? entries.find((entry) => entry.id === grantFor) ?? null : null;
  const grantList = grantEntry && grantsOf ? grantNeeds(grantEntry.plugin.permissions, grantsOf(grantEntry.id), grantEntry.plugin.tier, grantEntry.id, grantEntry.plugin.source) : [];

  const requestDisable = (entry: InstalledEntry) => {
    const dependents = findPluginDependents(entry.id, entries, "disable");
    if (!hasPluginDependents(dependents)) return false;
    setDisablePrompt({ entry, dependents });
    return true;
  };
  const openDetail = (id: string, tab: PluginDetailTab = "overview") => {
    requestPluginDetail(id, tab);
    onOpenPage?.("pluginsV3");
  };
  const act = (entry: InstalledEntry, action: RowAction) => {
    setActionError(null);
    const fail = (failure: unknown) => setActionError(errorText(failure));
    switch (action) {
      case "grant":
        return setGrantFor(entry.id);
      case "restart":
        return void restartPlugin(entry.id).catch(fail);
      case "turnOnProvider": {
        const provider = noteOfKind(entry.status, "waiting")?.provider;
        return void (provider ? setBuiltinPluginEnabled(provider, true).catch(fail) : undefined);
      }
      case "turnOnRequired": {
        const required = noteOfKind(entry.status, "requires")?.missing[0];
        return void (required ? marketClient.setEnabled({ id: required.id, enabled: true }).catch(fail) : undefined);
      }
      case "getRequired":
        requestMarketView({ detail: noteOfKind(entry.status, "requires")?.missing[0]?.id });
        return onOpenPage?.("pluginMarket");
      case "diagnostics":
        return openDetail(entry.id, "diagnosis");
      case "update":
      case "review":
      case "whatsNew":
        requestMarketView({ detail: entry.id });
        return onOpenPage?.("pluginMarket");
      case "log":
        return openDetail(entry.id, "activity");
      default:
        return openDetail(entry.id);
    }
  };

  let body;
  if (!hostOff && view.plugins === null) {
    body = <div className="plugin-page__summary"><LoaderCircle className="plugin-spin" size={13} strokeWidth={2.2} aria-hidden="true" />{text.loading}</div>;
  } else if (hostOff || (entries.length === 0 && stagedEntries.length === 0 && !live)) {
    body = (
      <p className="plugin-callout" data-hub="off">
        {text.hub.hostOff}{" "}
        <button className="plugin-link" type="button" onClick={() => onOpenPage?.("pluginsV3")}>{text.hub.openPlugins}</button>
      </p>
    );
  } else if (entries.length === 0 && stagedEntries.length === 0) {
    body = (
      <p className="plugin-callout" data-hub="empty">
        {text.hub.empty}{" "}
        <button className="plugin-link" type="button" onClick={() => onOpenPage?.("pluginMarket")}>{text.browseMarket}</button>
      </p>
    );
  } else {
    body = (
      <div className="plugin-hub">
        <div className="plugin-hub__grid" data-view={showDetail ? "detail" : "list"}>
          <PluginSettingsHubList
            groups={pluginHubGroups(entries, query)}
            staged={shownStaged}
            selectedId={selectedId}
            query={query}
            onQuery={setQuery}
            onPick={(id) => {
              setPicked(id);
              setShowDetail(true);
            }}
          />
          {selected ? (
            <PluginSettingsHubDetail
              entry={selected}
              stale={!live}
              onBack={() => setShowDetail(false)}
              onAction={(action) => act(selected, action)}
              onOpenDetail={() => openDetail(selected.id)}
              onRequestDisable={requestDisable}
            />
          ) : selectedStaged ? (
            <PluginSettingsHubStagedDetail
              entry={selectedStaged}
              onBack={() => setShowDetail(false)}
              onOpenPage={onOpenPage}
            />
          ) : null}
        </div>
      </div>
    );
  }
  return (
    <div className="plugin-page" data-plugin-hub={hostOff ? "off" : view.connection}>
      {live ? <SafeBanner view={view} onFindCulprit={() => onOpenPage?.("pluginDiagnostics")} /> : null}
      {actionError ? <p className="plugin-callout plugin-callout--bad" role="alert">{actionError}</p> : null}
      {body}
      {disablePrompt ? <PluginDisableConfirmModal entry={disablePrompt.entry} dependents={disablePrompt.dependents} onClose={() => setDisablePrompt(null)} /> : null}
      {grantEntry && grantList.length > 0 ? (
        <PluginGrantPrompt
          pluginId={grantEntry.id}
          title={grantEntry.title}
          needs={grantList}
          restart={grantEntry.status.label === "failed"}
          warning={grantEntry.revocation?.reasons}
          onClose={() => setGrantFor(null)}
          onOpenDetails={() => openDetail(grantEntry.id)}
        />
      ) : null}
    </div>
  );
}

function HostConnectedHub({ connect, onOpenPage }: { connect?: PluginHostConnector; onOpenPage?: OpenPage }) {
  const view = usePluginHostStatus(connect);
  return <PluginSettingsHubView view={view} onOpenPage={onOpenPage} />;
}

export function PluginSettingsHubPage({ connect, onOpenPage }: { connect?: PluginHostConnector; onOpenPage?: OpenPage }) {
  const hostEnabled = usePluginHostEnabled();
  if (hostEnabled === null) return <PluginSettingsHubView view={LOADING_VIEW} onOpenPage={onOpenPage} />;
  return hostEnabled ? <HostConnectedHub connect={connect} onOpenPage={onOpenPage} /> : <PluginSettingsHubView view={OFF_VIEW} hostOff onOpenPage={onOpenPage} />;
}
