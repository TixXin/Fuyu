import { useState } from "react";
import { LoaderCircle } from "lucide-react";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { setBuiltinPluginEnabled } from "../../features/plugin-kernel/api";
import { useBuiltinPlugins } from "../../features/plugin-kernel/useBuiltinPlugins";
import type { SettingsCategory } from "./categories";
import type { RowAction } from "./InstalledPluginRow";
import { installedEntries, type InstalledEntry } from "./pluginEntries";
import { restartPlugin } from "./pluginMarketActions";
import { requestMarketView, requestPluginDetail, type PluginDetailTab } from "./pluginPageHandoff";
import { SafeBanner } from "./PluginPageBanners";
import { usePluginSectionOwners } from "./PluginSettingsSections";
import { PluginSettingsHubDetail } from "./PluginSettingsHubDetail";
import { PluginSettingsHubList } from "./PluginSettingsHubList";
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
  const text = useTranslation().settings.pluginHost.page;
  const { locale } = useLocale();
  const errorText = useErrorText();
  const builtins = useBuiltinPlugins();
  const live = !hostOff && view.connection === "open";
  const catalog = usePluginMarketCatalog(live);
  const sectionOwners = usePluginSectionOwners();
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState<string | null>(null);
  const [showDetail, setShowDetail] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const builtinIds = new Set(builtins?.map((item) => item.id) ?? []);
  const entries = installedEntries(hostOff ? [] : view.plugins, builtinIds, catalog.snapshot, { live, runtime: "ready", builtins, hosted: hostOff ? null : view.plugins }, locale, sectionOwners);
  const selectedId = pluginHubSelection(entries, picked);
  const selected = entries.find((entry) => entry.id === selectedId) ?? null;

  const openDetail = (id: string, tab: PluginDetailTab = "overview") => {
    requestPluginDetail(id, tab);
    onOpenPage?.("pluginsV3");
  };
  const act = (entry: InstalledEntry, action: RowAction) => {
    setActionError(null);
    const fail = (failure: unknown) => setActionError(errorText(failure));
    switch (action) {
      case "restart":
        return void restartPlugin(entry.id).catch(fail);
      case "turnOnProvider": {
        const provider = entry.status.note?.kind === "waiting" ? entry.status.note.provider : null;
        return void (provider ? setBuiltinPluginEnabled(provider, true).catch(fail) : undefined);
      }
      case "diagnostics":
        return onOpenPage?.("pluginDiagnostics");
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
  } else if (hostOff || (entries.length === 0 && !live)) {
    body = (
      <p className="plugin-callout" data-hub="off">
        {text.hub.hostOff}{" "}
        <button className="plugin-link" type="button" onClick={() => onOpenPage?.("pluginsV3")}>{text.hub.openPlugins}</button>
      </p>
    );
  } else if (entries.length === 0) {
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
