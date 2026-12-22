import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { CloudOff, LoaderCircle, PowerOff, RefreshCw, ShieldCheck, Store, Upload } from "lucide-react";
import type { MarketCatalogPlugin, MarketCatalogSnapshot } from "@fuyu/plugin-services";
import type { PluginMarketScope, PluginMarketSort, PluginMarketSurface } from "../../i18n/sections/settings/pluginMarket";
import { ACTIONS_CATEGORY } from "../../features/actions/settings/market/actionMarketModel";
import { ActionMarketDetail } from "../../features/actions/settings/market/ActionMarketDetail";
import { ActionMarketSection } from "../../features/actions/settings/market/ActionMarketSection";
import { requestIslandPluginPage } from "../../features/plugin-kernel/api";
import { useDesktopWidgetsBridge } from "../../features/plugin-kernel/desktopWidgetsBridge";
import { useLocale, useTranslation } from "../../i18n";
import type { SettingsCategory } from "./categories";
import { PluginBundleModal } from "./PluginBundleModal";
import { marketPluginStage1Migration, openBuiltinMigrationSettings } from "./pluginBuiltinMigration";
import { PluginMarketBrowse } from "./PluginMarketBrowse";
import { PluginMarketDetailModal } from "./PluginMarketDetailModal";
import { PluginMarketEmpty } from "./PluginMarketEmpty";
import { PluginMarketToolbar } from "./PluginMarketToolbar";
import { marketClient } from "./pluginMarketActions";
import { announceMarketPackage } from "./pluginMarketBus";
import { bundledPluginNames, categoryCounts, filterPluginsByScope, filterPluginsBySurface, formatMarketTime, isCuratedPlugin, isDesktopWidgetPlugin, localized, newListings, recentUpdates, weeklyNewPlugins } from "./pluginMarketModel";
import { usePluginFilePicker } from "./PluginPageActions";
import { mergeBundles, requestedBundleIds } from "./pluginBundles";
import { onMarketViewRequest, requestPluginDetail, takeMarketViewRequest, type OpenedPluginPackage } from "./pluginPageHandoff";
import { pluginPlaces } from "./pluginReach";
import { marketActionCandidate } from "./pluginRowStatus";
import { usePluginInstallFlow } from "./usePluginInstallFlow";
import { usePluginMarketPackage } from "./usePluginMarketPackage";
import "./PluginPage.css";
import "./InstalledPlugins.css";
import "./PluginMarket.css";

export type PluginMarketHost = "open" | "connecting" | "off";

export interface PluginMarketViewProps {
  host: PluginMarketHost;
  snapshot: MarketCatalogSnapshot | null;
  hostedPluginIds?: ReadonlySet<string>;
  failure?: string | null;
  refreshing?: boolean;
  onRefresh?: () => void;
  onReload?: () => void;
  onOpenPage?: (page: SettingsCategory) => void;
  initialQuery?: string;
  initialScope?: PluginMarketScope;
  initialSurface?: PluginMarketSurface;
  initialDetail?: string | null;
  initialCategory?: string | null;
  initialBundles?: readonly string[];
  followRequests?: boolean;
  openedPackage?: OpenedPluginPackage | null;
  openedError?: string | null;
  onConsumePackage?: (seq: number) => void;
  requestedInstall?: string | null;
  onConsumeInstall?: (name: string) => void;
}

export function PluginMarketView({ host, snapshot, hostedPluginIds, failure = null, refreshing = false, onRefresh, onReload, onOpenPage, initialQuery = "", initialScope = "curated", initialSurface, initialDetail = null, initialCategory = null, initialBundles = [], followRequests = true, openedPackage, openedError, onConsumePackage, requestedInstall = null, onConsumeInstall }: PluginMarketViewProps) {
  const text = useTranslation().settings.pluginHost.marketPage;
  const { locale } = useLocale();
  const resolvedInitialSurface: PluginMarketSurface = initialSurface ?? (initialCategory === ACTIONS_CATEGORY ? "actions" : "island");
  const [query, setQuery] = useState(initialQuery);
  const [surface, setSurface] = useState<PluginMarketSurface>(resolvedInitialSurface);
  const [scope, setScope] = useState<PluginMarketScope>(initialScope);
  const [category, setCategory] = useState<string | null>(initialCategory === ACTIONS_CATEGORY ? null : initialCategory);
  const [sort, setSort] = useState<PluginMarketSort>("recommended");
  const [detailName, setDetailName] = useState<string | null>(initialDetail);
  const [bundleIds, setBundleIds] = useState<readonly string[]>(initialBundles);
  const [actionId, setActionId] = useState<string | null>(null);
  const [packageError, setPackageError] = useState<string | null>(null);
  const desktopWidgets = useDesktopWidgetsBridge();
  useEffect(() => {
    if (!followRequests) return;
    return onMarketViewRequest(() => {
      const request = takeMarketViewRequest();
      if (!request) return;
      setQuery(request.query ?? "");
      if (request.surface) {
        setSurface(request.surface);
        setCategory(request.category === ACTIONS_CATEGORY ? null : request.category ?? null);
      } else if (request.category === ACTIONS_CATEGORY) {
        setSurface("actions");
        setCategory(null);
      } else {
        setSurface("island");
        setCategory(request.category ?? null);
      }
      setDetailName(request.detail ?? null);
      setBundleIds(requestedBundleIds(request));
    });
  }, [followRequests]);
  const rawPlugins = snapshot?.plugins ?? [];
  const plugins = hostedPluginIds && hostedPluginIds.size > 0
    ? rawPlugins.map((plugin) => (plugin.pendingBuiltinMigration && hostedPluginIds.has(plugin.name) ? { ...plugin, pendingBuiltinMigration: null } : plugin))
    : rawPlugins;
  const bundles = snapshot?.bundles ?? [];
  const actions = snapshot?.actions ?? [];
  const openedAt = useMemo(() => (snapshot ? Date.now() : 0), [snapshot]);
  const newNames = newListings(plugins, snapshot?.marketSince, openedAt);
  const recentUpdateMap = recentUpdates(plugins, snapshot?.marketSince, openedAt);
  const flow = usePluginInstallFlow(onReload, snapshot ? { plugins, manualAllowed: snapshot.manualAllowed } : null);
  const file = usePluginFilePicker(announceMarketPackage);
  const offerFileRef = useRef(flow.offerFile);
  const offerInstallRef = useRef(flow.offer);
  useLayoutEffect(() => {
    offerFileRef.current = flow.offerFile;
    offerInstallRef.current = flow.offer;
  });
  const offerPackage = useCallback(async (base64: string, fileName: string) => {
    const inspected = await marketClient.inspectPackage({ base64 });
    setPackageError(null);
    offerFileRef.current(inspected, base64, fileName);
  }, []);
  usePluginMarketPackage(host === "open" && !flow.hasPending, openedPackage, onConsumePackage, offerPackage, setPackageError);
  useEffect(() => {
    if (host !== "open" || !snapshot || !requestedInstall) return;
    onConsumeInstall?.(requestedInstall);
    const target = requestedInstall.toLowerCase();
    const matched = snapshot.plugins.find((plugin) => plugin.name.toLowerCase() === target);
    if (!matched) {
      setQuery(requestedInstall);
      return;
    }
    if (marketActionCandidate(matched)) {
      setDetailName(null);
      offerInstallRef.current(matched);
      return;
    }
    setDetailName(matched.name);
  }, [host, onConsumeInstall, requestedInstall, snapshot]);

  const categoryName = (id: string) => (id === ACTIONS_CATEGORY ? text.actions.chip : text.categories[id] ?? id);
  const bundledNames = bundledPluginNames(bundles);
  const islandPlugins = filterPluginsBySurface(plugins, "island");
  const desktopWidgetPlugins = filterPluginsBySurface(plugins, "desktop-widget");
  const surfacePlugins = surface === "desktop-widget" ? desktopWidgetPlugins : islandPlugins;
  const curatedPlugins = filterPluginsByScope(surfacePlugins, "curated", bundledNames);
  const scopedPlugins = scope === "all" ? surfacePlugins : curatedPlugins;
  const weeklyNew = weeklyNewPlugins(scopedPlugins, snapshot?.marketSince, openedAt);
  const categories = categoryCounts(scopedPlugins);
  const surfaceCounts: Record<PluginMarketSurface, number> = {
    island: islandPlugins.length,
    "desktop-widget": desktopWidgetPlugins.length,
    actions: actions.length,
  };
  const nameOf = (id: string) => {
    const found = plugins.find((plugin) => plugin.name === id);
    return found ? localized(found.displayName, locale, id) : id;
  };
  const islandPages = new Set((snapshot?.installed ?? []).filter((item) => item.enabled && pluginPlaces(item.reach, null).includes("page")).map((item) => item.id));
  const desktopWidgetIds = new Set(desktopWidgets.widgetIds);
  const targetWidgetIdFor = (plugin: MarketCatalogPlugin) => (plugin.name === "@fuyu/weather" ? "weather" : plugin.name);
  const pinPluginToDesktop = (plugin: MarketCatalogPlugin) => {
    desktopWidgets.pinWidget(targetWidgetIdFor(plugin), plugin.name);
    if (onOpenPage) onOpenPage("appearance");
  };
  const handlers = {
    onOpen: (plugin: MarketCatalogPlugin) => setDetailName(plugin.name),
    onInstall: (plugin: MarketCatalogPlugin) => {
      setDetailName(null);
      flow.offer(plugin);
    },
    onManage: onOpenPage
      ? (plugin: MarketCatalogPlugin) => {
          const migration = marketPluginStage1Migration(plugin);
          if (migration && openBuiltinMigrationSettings(migration.builtinId, onOpenPage)) {
            setDetailName(null);
            return;
          }
          requestPluginDetail(plugin.name);
          onOpenPage("pluginsV3");
        }
      : undefined,
    onGoUpdate: onOpenPage ? () => onOpenPage("about") : undefined,
    canOpenOnIsland: (plugin: MarketCatalogPlugin) => !marketPluginStage1Migration(plugin) && plugin.enabled && !plugin.revoked && islandPages.has(plugin.name),
    onOpenOnIsland: (plugin: MarketCatalogPlugin) => void requestIslandPluginPage(plugin.name).catch((error: unknown) => console.error(`Failed to open ${plugin.name} on the island`, error)),
    canAddToDesktop: (plugin: MarketCatalogPlugin) => !marketPluginStage1Migration(plugin) && desktopWidgets.available && plugin.enabled && !plugin.revoked && isDesktopWidgetPlugin(plugin),
    isOnDesktop: (plugin: MarketCatalogPlugin) => desktopWidgets.enabled && desktopWidgetIds.has(targetWidgetIdFor(plugin)),
    onAddToDesktop: pinPluginToDesktop,
  };
  const pickSurface = (next: PluginMarketSurface) => {
    setSurface(next);
    setCategory(null);
    if (next !== "actions") setQuery("");
  };
  const pickCategory = (id: string | null) => {
    setQuery("");
    if (id === ACTIONS_CATEGORY) {
      setSurface("actions");
      setCategory(null);
      return;
    }
    setCategory((current) => (current === id ? null : id));
  };
  const pickedBundles = bundles.filter((bundle) => bundleIds.includes(bundle.id));
  const openBundle = mergeBundles(pickedBundles);
  const detailPlugin = detailName ? plugins.find((plugin) => plugin.name === detailName) ?? null : null;
  const marketError = failure ?? snapshot?.error ?? null;
  const shownError = packageError ?? openedError ?? null;
  const installed = snapshot ? snapshot.installed.length || plugins.filter((plugin) => plugin.installedVersion).length : 0;
  const time = snapshot?.updatedAt ? formatMarketTime(snapshot.updatedAt, locale) : null;
  const retry = onRefresh ? (
    <button className="plugin-btn plugin-btn--sm" type="button" disabled={refreshing} data-action="market-retry" onClick={onRefresh}>
      <RefreshCw className={refreshing ? "plugin-spin" : undefined} size={13} strokeWidth={2.2} aria-hidden="true" />
      {text.error.retry}
    </button>
  ) : null;
  const fileButton = (
    <button className="plugin-btn plugin-btn--sm" type="button" data-action="market-install-file" onClick={file.pick}>
      <Upload size={13} strokeWidth={2.2} aria-hidden="true" />
      {text.installFromFile}
    </button>
  );

  let body;
  if (host === "off") {
    body = (
      <PluginMarketEmpty kind="offline" icon={<PowerOff size={22} strokeWidth={1.8} />} title={text.offline.title} body={text.offline.body}>
        {onOpenPage ? <button className="plugin-btn plugin-btn--sm" type="button" onClick={() => onOpenPage("pluginsV3")}>{text.offline.openPlugins}</button> : null}
      </PluginMarketEmpty>
    );
  } else if (host === "connecting" || (!snapshot && !failure)) {
    body = (
      <>
        <div className="plugin-page__summary"><LoaderCircle className="plugin-spin" size={13} strokeWidth={2.2} aria-hidden="true" />{text.loading}</div>
        <PluginMarketToolbar query="" surface={surface} scope={scope} category={null} sort={sort} surfaceCounts={{ island: 0, "desktop-widget": 0, actions: 0 }} curatedCount={0} allCount={0} total={0} categories={[]} categoryName={categoryName} disabled onQuery={() => undefined} onSurface={() => undefined} onScope={() => undefined} onCategory={() => undefined} onSort={() => undefined} />
        <div className="market-grid" aria-busy="true" data-market-loading>
          {[46, 38, 52, 30, 44, 36].map((width) => (
            <div key={width} className="market-card market-card--skeleton">
              <div className="market-cover" />
              <div className="market-card__head">
                <span className="plugin-icon" />
                <div className="market-card__title"><span className="plugin-skeleton" style={{ width: `${width}%` }} /><span className="plugin-skeleton plugin-skeleton--thin" style={{ width: `${width - 14}%` }} /></div>
              </div>
              <span className="plugin-skeleton plugin-skeleton--thin" style={{ width: "90%" }} />
              <span className="plugin-skeleton plugin-skeleton--thin" style={{ width: "60%" }} />
            </div>
          ))}
        </div>
      </>
    );
  } else if (plugins.length === 0 && actions.length === 0 && marketError) {
    body = (
      <PluginMarketEmpty kind="error" icon={<CloudOff size={22} strokeWidth={1.8} />} title={text.error.title} body={text.error.body} detail={marketError}>
        {retry}
        {fileButton}
      </PluginMarketEmpty>
    );
  } else if (plugins.length === 0 && actions.length === 0) {
    body = (
      <PluginMarketEmpty kind="empty-index" icon={<Store size={22} strokeWidth={1.8} />} title={text.emptyIndex.title} body={text.emptyIndex.body}>
        {onRefresh ? <button className="plugin-btn plugin-btn--sm plugin-btn--primary" type="button" disabled={refreshing} onClick={onRefresh}>{text.refresh}</button> : null}
        {fileButton}
      </PluginMarketEmpty>
    );
  } else {
    body = (
      <>
        {marketError ? (
          <section className="plugin-banner plugin-banner--warn" data-market-cached>
            <span className="plugin-banner__icon"><CloudOff size={16} strokeWidth={2.2} aria-hidden="true" /></span>
            <div className="plugin-banner__title">{text.error.cachedTitle}</div>
            <div className="plugin-banner__body">{text.error.cachedBody(time)}</div>
            {retry ? <div className="plugin-banner__actions">{retry}</div> : null}
          </section>
        ) : null}
        <div className="plugin-page__summary market-meta">
          <b>{text.count(plugins.length)}</b>
          {time ? <span>{marketError ? text.cachedAt(time) : text.indexUpdated(time)}</span> : null}
          {onOpenPage && installed > 0 ? <button className="plugin-link" type="button" data-action="market-installed" onClick={() => onOpenPage("pluginsV3")}>{text.installedLink(installed)}</button> : null}
        </div>
        <PluginMarketToolbar query={query} surface={surface} scope={scope} category={category} sort={sort} surfaceCounts={surfaceCounts} curatedCount={curatedPlugins.length} allCount={surfacePlugins.length} total={scopedPlugins.length} categories={categories} categoryName={categoryName} onQuery={setQuery} onSurface={pickSurface} onScope={setScope} onCategory={pickCategory} onSort={setSort} />
        {surface === "desktop-widget" ? (
          <div className="market-surface-banner" data-market-desktop-banner>
            <span>{text.sections.desktopWidgetsBanner}</span>
            {onOpenPage ? <button className="plugin-link" type="button" data-action="market-open-desktop-settings" onClick={() => onOpenPage("appearance")}>{text.sections.openDesktopWidgetsSettings}</button> : null}
          </div>
        ) : null}
        {surface === "actions" ? (
          <ActionMarketSection actions={actions} query={query} sort={sort} available={snapshot?.actionsAvailable !== false} onOpen={setActionId} />
        ) : surface === "desktop-widget" && surfacePlugins.length === 0 && !query.trim() ? (
          <p className="plugin-foot" data-market-desktop-empty>{text.sections.emptyDesktopWidgets}</p>
        ) : (
          <PluginMarketBrowse plugins={surfacePlugins} scopedPlugins={scopedPlugins} bundles={surface === "island" ? bundles : []} weeklyNew={weeklyNew} newNames={newNames} recentUpdates={recentUpdateMap} query={query} scope={scope} category={category} sort={sort} categoryName={categoryName} handlers={handlers} onCategory={pickCategory} onShowAll={() => setScope("all")} onInstallFile={file.pick} onOpenBundle={(id) => setBundleIds([id])} onUpdated={onReload} />
        )}
        <p className="plugin-foot market-trust"><ShieldCheck size={13} strokeWidth={2.2} aria-hidden="true" />{text.trustLine}</p>
        {snapshot?.lastSource ? <p className="plugin-foot" data-market-source={snapshot.lastSource.name}>{text.downloadSource(snapshot.lastSource.name, formatMarketTime(snapshot.lastSource.at, locale))}</p> : null}
      </>
    );
  }

  return (
    <div className="plugin-page market-page" data-market-page>
      {shownError ? <p className="plugin-callout plugin-callout--bad" role="alert">{shownError}</p> : null}
      {body}
      {file.input}
      {detailPlugin ? <PluginMarketDetailModal plugin={detailPlugin} curated={isCuratedPlugin(detailPlugin, bundledNames)} isNew={newNames.has(detailPlugin.name)} recentUpdateVersion={recentUpdateMap.get(detailPlugin.name) ?? null} categoryName={categoryName} nameOf={nameOf} onClose={() => setDetailName(null)} onInstall={handlers.onInstall} onManage={handlers.onManage} onGoUpdate={handlers.onGoUpdate} canOpenOnIsland={handlers.canOpenOnIsland} onOpenOnIsland={handlers.onOpenOnIsland} canAddToDesktop={handlers.canAddToDesktop} isOnDesktop={handlers.isOnDesktop} onAddToDesktop={handlers.onAddToDesktop} /> : null}
      {openBundle ? <PluginBundleModal key={openBundle.id} bundle={openBundle} ids={pickedBundles.map((bundle) => bundle.id)} plugins={plugins} onClose={() => setBundleIds([])} onInstalled={onReload} /> : null}
      {actionId ? <ActionMarketDetail key={actionId} id={actionId} available={snapshot?.actionsAvailable !== false} onChanged={onReload} onClose={() => setActionId(null)} /> : null}
      {flow.modal}
    </div>
  );
}
