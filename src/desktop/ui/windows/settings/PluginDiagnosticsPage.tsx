import { useMemo, useState } from "react";
import { ArrowDown, ArrowUp, ChevronRight, Layers, Search, X } from "lucide-react";
import type { MarketCatalogSnapshot } from "@fuyu/plugin-services";
import { useLocale, useTranslation } from "../../i18n";
import { SettingsInfoHint } from "../../components/settings/SettingsInfoHint";
import type { BuiltinPluginName } from "../../i18n/sections/settings/pluginHost";
import type { BuiltinPlugin } from "../../features/plugin-kernel/api";
import { useBuiltinPlugins } from "../../features/plugin-kernel/useBuiltinPlugins";
import type { SettingsCategory } from "./categories";
import { PluginBisectCard } from "./PluginBisectCard";
import { MemoryCoreCard } from "./MemoryCoreCard";
import { BUILTIN_PAGES, megabytes, milliseconds } from "./pluginDisplay";
import { installedEntries } from "./pluginEntries";
import { cpuPercentOf, cpuShare, filterMonitorRows, heaviestRow, monitorRowId, formatHeapLabel, heapShare, resourceCount, significantHeapGrowth, sortMonitorRows, summarizeMonitorRows, type MonitorFilter, type MonitorRow, type MonitorSortKey, type SortDirection } from "./pluginMonitorModel";
import { RuntimeBanner, SafeBanner } from "./PluginPageBanners";
import { requestPluginDetail } from "./pluginPageHandoff";
import { stateOf } from "./pluginServiceStatus";
import type { RowDot } from "./pluginRowStatus";
import { usePluginHostNode } from "./usePluginHostNode";
import { usePluginHostEnabled, usePluginHostStatus, type PluginHostConnector, type PluginHostView } from "./usePluginHostStatus";
import { usePluginMarketCatalog } from "./usePluginMarketCatalog";
import "./PluginPage.css";
import "./PluginDiagnosticsPage.css";

const PREVIEW_ROWS = 8;

function SortHeader({ label, sortKey, activeKey, direction, align = "left", title, onSort }: {
  label: string;
  sortKey: Exclude<MonitorSortKey, "default">;
  activeKey: MonitorSortKey;
  direction: SortDirection;
  align?: "left" | "right";
  title?: string;
  onSort: (key: Exclude<MonitorSortKey, "default">) => void;
}) {
  const active = activeKey === sortKey;
  return (
    <th className={align === "right" ? "plugin-diag__num" : undefined} title={title} aria-sort={active ? (direction === "asc" ? "ascending" : "descending") : "none"}>
      <button
        type="button"
        className={`monitor-sort${align === "right" ? " monitor-sort--right" : ""}${active ? " monitor-sort--active" : ""}`}
        data-monitor-sort={sortKey}
        onClick={() => onSort(sortKey)}
      >
        <span>{label}</span>
        {active ? (direction === "asc" ? <ArrowUp size={12} strokeWidth={2.2} aria-hidden="true" /> : <ArrowDown size={12} strokeWidth={2.2} aria-hidden="true" />) : null}
      </button>
    </th>
  );
}

export function PluginDiagnosticsView({ view, hostOff = false, now = Date.now(), builtins: givenBuiltins, catalog = null, normalBytes, devBuild, onOpenPage }: {
  view: PluginHostView;
  hostOff?: boolean;
  now?: number;
  builtins?: readonly BuiltinPlugin[] | null;
  catalog?: MarketCatalogSnapshot | null;
  normalBytes?: number;
  devBuild?: boolean;
  onOpenPage?: (page: SettingsCategory) => void;
}) {
  const t = useTranslation().settings.pluginHost;
  const text = t.page.diagnostics;
  const { locale } = useLocale();
  const loadedBuiltins = useBuiltinPlugins();
  const builtins = givenBuiltins === undefined ? loadedBuiltins : givenBuiltins;
  const [pickedFilter, setFilter] = useState<MonitorFilter | null>(null);
  const [query, setQuery] = useState("");
  const [sortKey, setSortKey] = useState<MonitorSortKey>("default");
  const [sortDir, setSortDir] = useState<SortDirection>("desc");
  const [showAll, setShowAll] = useState(false);
  const { node, retry, markChecking } = usePluginHostNode(!hostOff && view.connection !== "open");
  const live = view.connection === "open";
  const builtinIds = useMemo(() => new Set(builtins?.map((item) => item.id) ?? []), [builtins]);
  const entries = useMemo(() => installedEntries(view.plugins, builtinIds, catalog, { live, runtime: "ready", builtins }, locale), [view.plugins, builtinIds, catalog, live, builtins, locale]);
  const hostById = useMemo(() => new Map((view.plugins ?? []).map((plugin) => [plugin.id, plugin])), [view.plugins]);

  const rows: MonitorRow[] = useMemo(() => [
    ...entries.map((entry) => ({
      id: entry.id,
      name: entry.title,
      builtin: false,
      dev: entry.plugin.source === "dev",
      dot: entry.status.dot,
      label: entry.status.label ? t.page.labels[entry.status.label] : t.page.running,
      usage: entry.plugin.usage,
    })),
    ...(builtins ?? []).map((builtin) => {
      const hosted = hostById.get(builtin.id);
      const state = hosted ? stateOf(hosted) : builtin.enabled ? "running" : "disabled";
      const dot: RowDot = state === "running" ? "ok" : state === "failed" || state === "auto-disabled" ? "bad" : state === "waiting" || state === "loading" ? "wait" : "off";
      return { id: builtin.id, name: t.builtinNames[builtin.id as BuiltinPluginName] ?? builtin.id, builtin: true, dot, label: t.states[state], usage: hosted?.usage };
    }),
  ], [entries, builtins, hostById, t]);

  const summary = useMemo(() => summarizeMonitorRows(rows), [rows]);
  const filter: MonitorFilter = pickedFilter ?? (summary.plugins > 0 ? "plugins" : "all");
  const heaviest = useMemo(() => heaviestRow(rows), [rows]);
  const filtered = useMemo(() => filterMonitorRows(rows, filter, query), [rows, filter, query]);
  const sorted = useMemo(() => sortMonitorRows(filtered, sortKey, sortDir), [filtered, sortKey, sortDir]);
  const isDefaultScope = (pickedFilter === null || filter === "all") && query.trim() === "";
  const visible = showAll || !isDefaultScope ? sorted : sorted.slice(0, PREVIEW_ROWS);

  const toggleSort = (next: Exclude<MonitorSortKey, "default">) => {
    if (sortKey === next) {
      setSortDir((current) => (current === "desc" ? "asc" : "desc"));
      return;
    }
    setSortKey(next);
    setSortDir(next === "name" ? "asc" : "desc");
  };

  const openRow = (row: MonitorRow) => {
    if (row.builtin) {
      const page = BUILTIN_PAGES[row.id as BuiltinPluginName];
      if (page) onOpenPage?.(page);
      return;
    }
    requestPluginDetail(row.id, "activity");
    onOpenPage?.("pluginsV3");
  };
  const openPlugin = (id: string) => {
    requestPluginDetail(id);
    onOpenPage?.("pluginsV3");
  };

  const filterTabs: { key: MonitorFilter; label: string; count: number; alert?: boolean }[] = [
    { key: "plugins", label: text.filters.plugins, count: summary.plugins },
    { key: "builtins", label: text.filters.builtins, count: summary.builtins },
    { key: "issues", label: text.filters.issues, count: summary.issues, alert: summary.issues > 0 },
    { key: "all", label: text.filters.all, count: summary.total },
  ];
  const findCulprit = () => document.querySelector("[data-bisect-phase]")?.scrollIntoView({ block: "center" });

  return (
    <div className="plugin-page plugin-diag">
      {hostOff ? null : <RuntimeBanner node={node} onRetry={retry} onImported={markChecking} />}
      {live ? <SafeBanner view={view} onFindCulprit={findCulprit} /> : null}

      <MemoryCoreCard
        view={view}
        hostOff={hostOff}
        now={now}
        heaviest={heaviest?.name ?? null}
        normalBytes={normalBytes}
        devBuild={devBuild}
        onOpenHeaviest={heaviest ? () => openRow(heaviest) : undefined}
        onFindCulprit={live && summary.plugins > 1 ? findCulprit : undefined}
      />

      <section className="plugin-card monitor-modules">
        <header className="monitor-modules__head">
          <div className="monitor-card__title-wrap">
            <span className="monitor-card__icon" aria-hidden="true">
              <Layers size={15} strokeWidth={2.1} />
            </span>
            <div className="monitor-card__titles">
              <h3 className="monitor-card__title">
                {text.allModules}
                <SettingsInfoHint content={<span data-monitor-note="">{text.footnote}</span>} />
              </h3>
              <span className="monitor-card__sub">{text.allModulesMeta(summary.plugins, summary.builtins)}</span>
            </div>
          </div>
          <div className="monitor-toolbar">
            <div className="monitor-filters" role="tablist" aria-label={t.page.filtersLabel}>
              {filterTabs.map((tab) => (
                <button
                  key={tab.key}
                  type="button"
                  role="tab"
                  aria-selected={filter === tab.key}
                  className={`monitor-filter${filter === tab.key ? " monitor-filter--active" : ""}${tab.alert ? " monitor-filter--alert" : ""}`}
                  data-monitor-filter={tab.key}
                  onClick={() => setFilter(tab.key)}
                >
                  <span>{tab.label}</span>
                  <span className="monitor-filter__count">{tab.count}</span>
                </button>
              ))}
            </div>
            <label className="plugin-search monitor-search">
              <Search size={13} strokeWidth={2} aria-hidden="true" />
              <input
                type="search"
                value={query}
                placeholder={text.searchPlaceholder}
                aria-label={text.searchPlaceholder}
                data-monitor-search=""
                onChange={(event) => setQuery(event.currentTarget.value)}
              />
              {query ? (
                <button
                  type="button"
                  className="plugin-search__clear"
                  aria-label={t.clearSearch}
                  onClick={() => setQuery("")}
                >
                  <X size={12} strokeWidth={2.2} aria-hidden="true" />
                </button>
              ) : null}
            </label>
          </div>
        </header>

        {visible.length === 0 ? (
          <p className="monitor-empty">{text.noMatches}</p>
        ) : (
          <div className="plugin-diag__scroll">
            <table className="plugin-diag__table">
              <thead>
                <tr>
                  <SortHeader label={text.name} sortKey="name" activeKey={sortKey} direction={sortDir} onSort={toggleSort} />
                  <th>{t.stateCol}</th>
                  <SortHeader label={text.heapCol} sortKey="memory" activeKey={sortKey} direction={sortDir} align="right" title={text.heapColTitle} onSort={toggleSort} />
                  <SortHeader label={text.cpuCol} sortKey="cpu" activeKey={sortKey} direction={sortDir} align="right" title={text.cpuColTitle} onSort={toggleSort} />
                  <SortHeader label={t.errors} sortKey="errors" activeKey={sortKey} direction={sortDir} align="right" onSort={toggleSort} />
                  <th className="monitor-col-go" aria-hidden="true" />
                </tr>
              </thead>
              <tbody>
                {visible.map((row) => {
                  const u = row.usage;
                  const resources = resourceCount(u);
                  const ratio = cpuShare(u?.cpuMs, summary.maxCpuMs);
                  const memRatio = heapShare(u?.heapBytes, summary.maxHeapBytes);
                  const memLabel = formatHeapLabel(u?.heapBytes, text.heapTiny, megabytes);
                  const growth = significantHeapGrowth(u?.heapDeltaBytes);
                  const cpuPercent = cpuPercentOf(u?.cpuMs, summary.totalCpuMs);
                  const extra = u ? [u.applyMs !== null ? `${t.apply} ${milliseconds(u.applyMs)}` : null, resources !== null ? `${t.resourcesCol}: ${text.resourceBreakdown(u.timers, u.listeners, u.services, u.clients)}` : null].filter(Boolean).join("\n") : "";
                  const rowTitle = [row.builtin ? text.openBuiltinTitle : text.openPluginTitle, extra].filter(Boolean).join("\n");
                  return (
                    <tr
                      key={row.id}
                      data-diag-row={row.id}
                      tabIndex={0}
                      title={rowTitle}
                      onClick={() => openRow(row)}
                      onKeyDown={(event) => event.key === "Enter" && openRow(row)}
                    >
                      <td>
                        <span className="plugin-diag__name">
                          <span className={`plugin-diag__dot plugin-icon__dot--${row.dot}`} aria-hidden="true" />
                          {row.name !== row.id ? (
                            <>
                              <span className="plugin-diag__name-text">{row.name}</span>
                              <span className="plugin-diag__id">{monitorRowId(row)}</span>
                            </>
                          ) : <span className="plugin-diag__name-text">{monitorRowId(row)}</span>}
                          <span className={`plugin-diag__kind${row.builtin ? "" : " plugin-diag__kind--plugin"}`}>
                            {row.builtin ? text.kindBuiltin : text.kindPlugin}
                          </span>
                          {row.dev ? <span className="plugin-diag__kind plugin-diag__kind--dev">{text.kindDev}</span> : null}
                        </span>
                      </td>
                      <td>
                        <span className={`monitor-status monitor-status--${row.dot}`}>{row.label}</span>
                      </td>
                      <td className="plugin-diag__num" data-diag-heap={typeof u?.heapBytes === "number" ? String(u.heapBytes) : undefined} title={growth ? text.heapDeltaTitle(megabytes(growth)) : text.heapColTitle}>
                        <div className="monitor-cpu-cell">
                          {growth ? <span className="monitor-growth-pill" data-heap-growth="">+{megabytes(growth)}</span> : null}
                          <span className={memLabel === text.heapTiny || memLabel === "–" ? "monitor-zero" : undefined}>{memLabel}</span>
                          {typeof u?.heapBytes === "number" ? (
                            <span className="monitor-bar monitor-bar--mem" aria-hidden="true">
                              <i style={{ width: `${Math.round(memRatio * 100)}%` }} />
                            </span>
                          ) : null}
                        </div>
                      </td>
                      <td className="plugin-diag__num" data-diag-cpu={cpuPercent === null ? undefined : String(Math.round(cpuPercent))} title={u ? `${milliseconds(u.cpuMs)} · ${t.calls(u.calls)}` : undefined}>
                        <div className="monitor-cpu-cell">
                          <span className={cpuPercent === null || cpuPercent < 1 ? "monitor-zero" : undefined}>{cpuPercent === null ? "–" : cpuPercent < 1 ? text.cpuTiny : `${Math.round(cpuPercent)}%`}</span>
                          <span className="monitor-bar" aria-hidden="true">
                            <i style={{ width: `${Math.round(ratio * 100)}%` }} />
                          </span>
                        </div>
                      </td>
                      <td className="plugin-diag__num">
                        {u ? (
                          u.errors > 0 ? <span className="monitor-err-pill">{u.errors}</span> : <span className="monitor-zero">0</span>
                        ) : "–"}
                      </td>
                      <td className="monitor-col-go">
                        <ChevronRight className="monitor-go" size={14} strokeWidth={2} aria-hidden="true" />
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}

        {isDefaultScope && sorted.length > PREVIEW_ROWS ? (
          <div className="plugin-diag__more">
            <button className="plugin-link" type="button" data-action="diag-show-all" onClick={() => setShowAll((value) => !value)}>
              {showAll ? text.showLess : text.showAll(sorted.length)}
            </button>
          </div>
        ) : null}
      </section>

      <PluginBisectCard plugins={entries.map((entry) => ({ id: entry.id, title: entry.title }))} onBisect={live ? view.bisect : undefined} onOpenPlugin={openPlugin} />

    </div>
  );
}

function ConnectedDiagnostics({ connect, onOpenPage }: { connect?: PluginHostConnector; onOpenPage?: (page: SettingsCategory) => void }) {
  const view = usePluginHostStatus(connect);
  const catalog = usePluginMarketCatalog(view.connection === "open");
  return <PluginDiagnosticsView view={view} catalog={catalog.snapshot} onOpenPage={onOpenPage} />;
}

const OFF_VIEW: PluginHostView = { connection: "closed", plugins: [], host: null, memory: null, safeMode: null };

export function PluginDiagnosticsPage({ connect, onOpenPage }: { connect?: PluginHostConnector; onOpenPage?: (page: SettingsCategory) => void }) {
  const hostEnabled = usePluginHostEnabled();
  if (hostEnabled === null) return null;
  return hostEnabled ? <ConnectedDiagnostics connect={connect} onOpenPage={onOpenPage} /> : <PluginDiagnosticsView view={OFF_VIEW} hostOff onOpenPage={onOpenPage} />;
}
