import { useEffect, useRef, useState } from "react";
import type { MarketCatalogSnapshot } from "@fuyu/plugin-services";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { onPluginPackageOpen, setBuiltinPluginEnabled, type BuiltinPlugin, type HostNodeStatus } from "../../features/plugin-kernel/api";
import { useBuiltinPlugins } from "../../features/plugin-kernel/useBuiltinPlugins";
import { ShellIntegrationSettings } from "../../features/updater/shell-open/ShellIntegrationSettings";
import type { SettingsCategory } from "./categories";
import type { RowAction } from "./InstalledPluginRow";
import { InstalledPluginList } from "./InstalledPluginList";
import { InstalledPluginSuggestions } from "./InstalledPluginSuggestions";
import { InstalledPluginsEmpty } from "./InstalledPluginsEmpty";
import { PluginBarUsage } from "./PluginBarUsage";
import { openBuiltinMigrationSettings, stagedBuiltinMigrations } from "./pluginBuiltinMigration";
import { PluginDetailModal } from "./PluginDetailModal";
import { PluginDisableConfirmModal } from "./PluginDisableConfirmModal";
import { PluginDevLogModal } from "./PluginDevLogModal";
import { findPluginDependents, hasPluginDependents, type PluginDependents } from "./pluginDependents";
import { PluginGrantAllPrompt } from "./PluginGrantAllPrompt";
import { PluginGrantPrompt } from "./PluginGrantPrompt";
import { grantNeeds, grantRequests, missingGrantCounts, type PluginGrantRequest } from "./pluginGrantNeeds";
import { installedEntries, type InstalledEntry, type InstalledFilter } from "./pluginEntries";
import { marketClient, restartPlugin } from "./pluginMarketActions";
import { noteOfKind } from "./pluginRowStatus";
import { PluginHostLoading } from "./PluginHostLoading";
import { PluginPageBanners } from "./PluginPageBanners";
import { PluginServiceTakeoverSection } from "./PluginServiceTakeoverSection";
import { PluginStagedMigrationList } from "./PluginStagedMigrationList";
import { usePluginSectionOwners } from "./PluginSettingsSections";
import { usePluginFilePicker } from "./PluginPageActions";
import { onPluginDetailRequest, pullPendingPackage, requestMarketView, takePluginDetailRequest, type PluginDetailRequest, type PluginDetailTab } from "./pluginPageHandoff";
import { usePluginBarUsage, type BarUsageView } from "./usePluginBarUsage";
import { usePluginGrants } from "./usePluginGrants";
import { usePluginHostNode } from "./usePluginHostNode";
import { usePluginHostEnabled, usePluginHostStatus, type PluginHostConnector, type PluginHostView } from "./usePluginHostStatus";
import { usePluginInstallFlow } from "./usePluginInstallFlow";
import { usePluginMarketCatalog } from "./usePluginMarketCatalog";
import { V2PluginMigrationCard } from "./V2PluginMigrationCard";
import "./PluginPage.css";
import "./InstalledPlugins.css";

interface OpenDetail {
  id: string;
  tab: PluginDetailTab;
  uninstall: boolean;
  request?: PluginDetailRequest;
  nonce?: number;
}

const OFF_VIEW: PluginHostView = { connection: "closed", plugins: [], host: null, memory: null, safeMode: null };
const LOADING_VIEW: PluginHostView = { ...OFF_VIEW, connection: "connecting", plugins: null };

function usePackageRedirect(onOpenPage?: (page: SettingsCategory) => void) {
  const errorText = useErrorText();
  useEffect(() => {
    if (!onOpenPage) return;
    let cancelled = false;
    let stop: (() => void) | null = null;
    const sync = () =>
      void pullPendingPackage(errorText).then(({ pkg, error }) => {
        if (!cancelled && (pkg || error)) onOpenPage("pluginMarket");
      });
    sync();
    void onPluginPackageOpen(sync)
      .then((unlisten) => (cancelled ? unlisten() : (stop = unlisten)))
      .catch(() => undefined);
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [errorText, onOpenPage]);
}

export function PluginsView({ view, hostOff = false, node: givenNode, builtins: givenBuiltins, snapshot: givenSnapshot, initialDetail = null, barUsage, onOpenPage }: {
  view: PluginHostView;
  hostOff?: boolean;
  barUsage?: BarUsageView;
  initialDetail?: PluginDetailRequest | null;
  node?: HostNodeStatus | null;
  builtins?: readonly BuiltinPlugin[] | null;
  snapshot?: MarketCatalogSnapshot | null;
  onOpenPage?: (page: SettingsCategory) => void;
}) {
  const text = useTranslation().settings.pluginHost.page;
  const learnMore = useTranslation().settings.aboutPlugins.learnMore;
  const { locale } = useLocale();
  const loadedBuiltins = useBuiltinPlugins();
  const builtins = givenBuiltins === undefined ? loadedBuiltins : givenBuiltins;
  const live = !hostOff && view.connection === "open";
  const watched = usePluginHostNode(!hostOff && givenNode === undefined && view.connection !== "open");
  const node = givenNode === undefined ? watched.node : givenNode;
  const catalog = usePluginMarketCatalog(live && givenSnapshot === undefined);
  const marketSnap = givenSnapshot === undefined ? catalog.snapshot : givenSnapshot;
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<InstalledFilter>("all");
  const [detail, setDetail] = useState<OpenDetail | null>(initialDetail ? { ...initialDetail, uninstall: false, request: initialDetail } : null);
  const install = usePluginInstallFlow(catalog.reload, undefined, {
    plugins: hostOff ? null : view.plugins,
    onOpenSettings: (id) => setDetail({ id, tab: "settings", uninstall: false }),
    onOpenDetails: (id) => setDetail({ id, tab: "overview", uninstall: false }),
  });
  useEffect(() => {
    if (initialDetail) setDetail((current) => (current?.request === initialDetail ? current : { ...initialDetail, uninstall: false, request: initialDetail, nonce: (current?.nonce ?? 0) + 1 }));
  }, [initialDetail]);
  const [actionError, setActionError] = useState<string | null>(null);
  const [devLogFor, setDevLogFor] = useState<string | null>(null);
  const [disablePrompt, setDisablePrompt] = useState<{ entry: InstalledEntry; dependents: PluginDependents } | null>(null);
  const errorText = useErrorText();
  const file = usePluginFilePicker(() => onOpenPage?.("pluginMarket"));

  const runtime = node?.state === "downloading" || node?.state === "checking" ? "downloading" : node?.state === "failed" ? "failed" : "ready";
  const builtinIds = new Set(builtins?.map((item) => item.id) ?? []);
  const sectionOwners = usePluginSectionOwners();
  const grantsOf = usePluginGrants(live);
  const missingGrants = missingGrantCounts(hostOff ? null : view.plugins, grantsOf);
  const entries = installedEntries(hostOff ? [] : view.plugins, builtinIds, marketSnap, { live, runtime, builtins, hosted: hostOff ? null : view.plugins, missingGrants }, locale, sectionOwners);
  const hostedPluginIds = new Set((hostOff ? [] : view.plugins ?? []).map((item) => item.id));
  const stagedEntries = hostOff ? [] : stagedBuiltinMigrations(marketSnap, hostedPluginIds, locale);
  const stagedDetailTarget = detail && !entries.some((entry) => entry.id === detail.id)
    ? stagedEntries.find((item) => item.id === detail.id) ?? null
    : null;
  useEffect(() => {
    if (!stagedDetailTarget) return;
    if (openBuiltinMigrationSettings(stagedDetailTarget.builtinId, onOpenPage)) {
      setDetail(null);
    }
  }, [onOpenPage, stagedDetailTarget]);
  const [grantFor, setGrantFor] = useState<string | null>(null);
  const [grantAll, setGrantAll] = useState<PluginGrantRequest[] | null>(null);
  const grantable = grantRequests(entries, grantsOf);
  const prompted = useRef(new Set<string>());
  const blockedByGrant = entries.find((entry) => entry.status.label === "failed" && entry.status.note?.kind === "grant" && !prompted.current.has(entry.id))?.id ?? null;
  useEffect(() => {
    if (!blockedByGrant || grantFor || grantAll || detail) return;
    prompted.current.add(blockedByGrant);
    setGrantFor(blockedByGrant);
  }, [blockedByGrant, grantFor, grantAll, detail]);
  const grantEntry = grantFor && grantsOf ? entries.find((entry) => entry.id === grantFor) ?? null : null;
  const grantList = grantEntry && grantsOf ? grantNeeds(grantEntry.plugin.permissions, grantsOf(grantEntry.id), grantEntry.plugin.tier, grantEntry.id, grantEntry.plugin.source) : [];
  const stale = !live;
  const selected = detail ? entries.find((entry) => entry.id === detail.id) ?? null : null;
  const devLogEntry = devLogFor && view.devTools ? entries.find((entry) => entry.id === devLogFor) ?? null : null;

  const openMarket = (request?: { detail?: string; query?: string }) => {
    if (request) requestMarketView(request);
    onOpenPage?.("pluginMarket");
  };
  const requestDisable = (entry: InstalledEntry) => {
    const dependents = findPluginDependents(entry.id, entries, "disable");
    if (!hasPluginDependents(dependents)) return false;
    setDisablePrompt({ entry, dependents });
    return true;
  };
  const fail = (failure: unknown) => setActionError(errorText(failure));

  const act = (entry: InstalledEntry, action: RowAction) => {
    setActionError(null);
    switch (action) {
      case "grant":
        return setGrantFor(entry.id);
      case "restart":
        return void restartPlugin(entry.id).catch(fail);
      case "log":
        return setDetail({ id: entry.id, tab: "activity", uninstall: false });
      case "trust":
        return setDetail({ id: entry.id, tab: "overview", uninstall: false });
      case "uninstall":
        return setDetail({ id: entry.id, tab: "overview", uninstall: true });
      case "turnOnProvider": {
        const provider = noteOfKind(entry.status, "waiting")?.provider;
        return void (provider ? setBuiltinPluginEnabled(provider, true).catch(fail) : undefined);
      }
      case "turnOnRequired": {
        const required = noteOfKind(entry.status, "requires")?.missing[0];
        return void (required ? marketClient.setEnabled({ id: required.id, enabled: true }).catch(fail) : undefined);
      }
      case "getRequired":
        setDetail(null);
        return openMarket({ detail: noteOfKind(entry.status, "requires")?.missing[0]?.id });
      case "diagnostics":
        return setDetail((current) => ({ id: entry.id, tab: "diagnosis", uninstall: false, nonce: (current?.nonce ?? 0) + 1 }));
      case "update":
        return entry.market ? install.offer(entry.market) : undefined;
      case "devLog":
        return setDevLogFor(entry.id);
      case "devReload":
        return void view.devTools?.reload(entry.id).catch(fail);
      case "review":
      case "whatsNew":
        setDetail(null);
        return openMarket({ detail: entry.id });
    }
  };

  const loading = !hostOff && view.plugins === null;
  return (
    <div className="plugin-page" data-plugin-page={hostOff ? "off" : view.connection}>
      <V2PluginMigrationCard onOpenMarket={onOpenPage ? (name) => openMarket(name ? { detail: name } : undefined) : undefined} />
      <PluginPageBanners
        view={view}
        hostOff={hostOff}
        node={node}
        onRetryNode={watched.retry}
        onImportedNode={watched.markChecking}
        entries={entries}
        onOpenDiagnostics={() => onOpenPage?.("pluginDiagnostics")}
        onOnlyAttention={() => setFilter("attention")}
        onOpenMarket={onOpenPage ? (name) => openMarket({ detail: name }) : undefined}
        grantCount={grantable.length}
        onAllowAll={() => setGrantAll(grantable)}
        onUpdate={install.offer}
        onUpdated={catalog.reload}
      />
      {actionError ? <p className="plugin-callout plugin-callout--bad" role="alert">{actionError}</p> : null}
      {loading && runtime === "failed" ? null : loading ? (
        <>
          <PluginHostLoading text={text.loading} starting={view.connection === "connecting" && node?.state !== "downloading"} />
          <div className="plugin-list" aria-busy="true">
            {[28, 36, 22].map((width) => (
              <div key={width} className="plugin-row plugin-row--skeleton">
                <span className="plugin-icon" />
                <div className="plugin-row__main">
                  <span className="plugin-skeleton" style={{ width: `${width}%` }} />
                  <span className="plugin-skeleton plugin-skeleton--thin" style={{ width: `${width + 25}%` }} />
                </div>
              </div>
            ))}
          </div>
        </>
      ) : entries.length === 0 && !hostOff ? (
        <>
          <PluginStagedMigrationList entries={stagedEntries} onOpenPage={onOpenPage} />
          <InstalledPluginsEmpty snapshot={marketSnap} onBrowse={() => openMarket()} onInstallFile={file.pick} onInstall={install.offer} />
        </>
      ) : entries.length > 0 ? (
        <>
          <InstalledPluginList
          entries={entries}
          stale={stale}
          query={query}
          filter={filter}
          onQuery={setQuery}
          onFilter={setFilter}
          onOpen={(entry, tab = "overview") => setDetail({ id: entry.id, tab, uninstall: false })}
          onAction={act}
          onSearchMarket={() => openMarket({ query })}
          onRequestDisable={requestDisable}
          />
          <PluginStagedMigrationList entries={stagedEntries} onOpenPage={onOpenPage} />
          <PluginBarUsage entries={entries} usage={stale ? undefined : barUsage} onOpenSettings={(id) => setDetail({ id, tab: "settings", uninstall: false })} />
          <PluginServiceTakeoverSection
            plugins={hostOff ? null : view.plugins}
            services={hostOff ? null : view.services}
            entries={entries}
            builtins={builtins}
            stale={stale}
            onOpenPlugin={(id) => setDetail({ id, tab: "overview", uninstall: false })}
          />
          <InstalledPluginSuggestions snapshot={marketSnap} onBrowse={() => openMarket()} onInstall={install.offer} />
        </>
      ) : null}
      <ShellIntegrationSettings />
      <p className="plugin-foot" data-footnote>
        {text.footnote.before}
        <button className="plugin-link" type="button" data-action="open-overview" onClick={() => onOpenPage?.("overview")}>{text.footnote.link}</button>
        {text.footnote.after}
        {" "}
        <button className="plugin-link" type="button" data-action="open-about-plugins" onClick={() => onOpenPage?.("aboutPlugins")}>{learnMore}</button>
      </p>
      {file.input}
      {selected && detail ? (
        <PluginDetailModal
          key={`${selected.id}:${detail.tab}:${detail.uninstall}:${detail.nonce ?? 0}`}
          entry={selected}
          initialTab={detail.tab}
          startUninstall={detail.uninstall}
          stale={stale}
          readAccess={live ? view.access : undefined}
          diagnosis={{
            read: live ? view.diagnose : undefined,
            plugins: entries,
            market: marketSnap,
            onOpenPlugin: (id) => setDetail({ id, tab: "diagnosis", uninstall: false }),
            onOpenMarket: (name) => {
              setDetail(null);
              openMarket({ detail: name });
            },
          }}
          onClose={() => setDetail(null)}
          onAction={(action) => act(selected, action)}
          onRequestDisable={requestDisable}
          onOpenShortcuts={onOpenPage ? () => onOpenPage("shortcuts") : undefined}
        />
      ) : null}
      {disablePrompt ? <PluginDisableConfirmModal entry={disablePrompt.entry} dependents={disablePrompt.dependents} onClose={() => setDisablePrompt(null)} /> : null}
      {devLogEntry && view.devTools ? <PluginDevLogModal entry={devLogEntry} tools={view.devTools} onReload={() => act(devLogEntry, "devReload")} onClose={() => setDevLogFor(null)} /> : null}
      {install.modal}
      {grantAll ? <PluginGrantAllPrompt requests={grantAll} onClose={() => setGrantAll(null)} /> : null}
      {grantEntry && grantList.length > 0 ? (
        <PluginGrantPrompt
          pluginId={grantEntry.id}
          title={grantEntry.title}
          needs={grantList}
          restart={grantEntry.status.label === "failed"}
          warning={grantEntry.revocation?.reasons}
          onClose={() => setGrantFor(null)}
          onOpenDetails={() => {
            setGrantFor(null);
            setDetail({ id: grantEntry.id, tab: "overview", uninstall: false });
          }}
        />
      ) : null}
    </div>
  );
}

function HostConnectedPage({ connect, initialDetail, onOpenPage }: { connect?: PluginHostConnector; initialDetail: PluginDetailRequest | null; onOpenPage?: (page: SettingsCategory) => void }) {
  const view = usePluginHostStatus(connect);
  const bar = usePluginBarUsage(view.connection === "open");
  return <PluginsView view={view} initialDetail={initialDetail} barUsage={bar.usage} onOpenPage={onOpenPage} />;
}

export function PluginsSettingsPage({ connect, onOpenPage }: { connect?: PluginHostConnector; onOpenPage?: (page: SettingsCategory) => void }) {
  const hostEnabled = usePluginHostEnabled();
  const [initialDetail, setInitialDetail] = useState(takePluginDetailRequest);
  useEffect(
    () =>
      onPluginDetailRequest(() => {
        const request = takePluginDetailRequest();
        if (request) setInitialDetail(request);
      }),
    [],
  );
  usePackageRedirect(onOpenPage);
  if (hostEnabled === null) return <PluginsView view={LOADING_VIEW} node={null} onOpenPage={onOpenPage} />;
  return hostEnabled ? <HostConnectedPage connect={connect} initialDetail={initialDetail} onOpenPage={onOpenPage} /> : <PluginsView view={OFF_VIEW} hostOff node={null} onOpenPage={onOpenPage} />;
}

