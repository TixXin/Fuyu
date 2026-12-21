import { useState } from "react";
import { ExternalLink, Search, Upload } from "lucide-react";
import type { MarketCatalogBundle, MarketCatalogPlugin } from "@fuyu/plugin-services";
import type { PluginMarketScope, PluginMarketSort } from "../../i18n/sections/settings/pluginMarket";
import { useTranslation } from "../../i18n";
import { usePinyin } from "../../lib/pinyin/usePinyin";
import { visibleBundles } from "./pluginBundles";
import { PluginMarketBundles } from "./PluginMarketBundles";
import { PluginMarketCard, type MarketCardHandlers } from "./PluginMarketCard";
import { PluginMarketEmpty } from "./PluginMarketEmpty";
import { openPluginDocs } from "./pluginMarketActions";
import { PluginMarketInstalled } from "./PluginMarketInstalled";
import { PluginMarketUpdates } from "./PluginMarketUpdates";
import { PluginMarketWeeklyNew } from "./PluginMarketWeeklyNew";
import { browseSections, categoryCounts, categoryNameMap, inCategory, includeUpdatablePlugins, sortPlugins } from "./pluginMarketModel";
import { queryWantsPinyin, searchMarket } from "./marketSearch";

export function PluginMarketBrowse({ plugins, scopedPlugins, bundles, weeklyNew = [], newNames, recentUpdates, query, scope, category, sort, categoryName, handlers, onCategory, onShowAll, onInstallFile, onOpenBundle, onUpdated }: {
  plugins: readonly MarketCatalogPlugin[];
  scopedPlugins: readonly MarketCatalogPlugin[];
  bundles: readonly MarketCatalogBundle[];
  weeklyNew?: readonly MarketCatalogPlugin[];
  newNames: ReadonlySet<string>;
  recentUpdates?: ReadonlyMap<string, string>;
  query: string;
  scope: PluginMarketScope;
  category: string | null;
  sort: PluginMarketSort;
  categoryName: (id: string) => string;
  handlers: MarketCardHandlers;
  onCategory: (id: string | null) => void;
  onShowAll: () => void;
  onInstallFile: () => void;
  onOpenBundle: (id: string) => void;
  onUpdated?: () => void;
}) {
  const text = useTranslation().settings.pluginHost.marketPage;
  const [ownedOpen, setOwnedOpen] = useState<boolean | null>(null);
  const pinyin = usePinyin(queryWantsPinyin(query));
  const shownBundles = visibleBundles(bundles, query, category);
  const bundleRow = <PluginMarketBundles bundles={shownBundles} plugins={plugins} onOpen={onOpenBundle} />;
  const weeklyNewRow = <PluginMarketWeeklyNew plugins={weeklyNew} onOpen={handlers.onOpen} />;
  const grid = (list: readonly MarketCatalogPlugin[]) => (
    <div className="market-grid">
      {list.map((plugin) => <PluginMarketCard key={plugin.name} plugin={plugin} categoryName={categoryName} isNew={newNames.has(plugin.name)} recentUpdateVersion={recentUpdates?.get(plugin.name) ?? null} {...handlers} />)}
    </div>
  );
  const moreInAllRow = (hiddenCount: number) => (hiddenCount > 0 ? (
    <div className="market-scope-more" data-market-more-all={hiddenCount}>
      <span>{text.sections.moreInAll(hiddenCount)}</span>
      <button className="plugin-link" type="button" data-action="market-show-all" onClick={onShowAll}>{text.sections.showAll}</button>
    </div>
  ) : null);

  if (query.trim()) {
    const names = categoryNameMap(plugins, categoryName);
    const found = searchMarket(sortPlugins(plugins, sort), query, names, pinyin);
    if (found.length === 0 && shownBundles.length === 0) {
      return (
        <PluginMarketEmpty kind="no-result" icon={<Search size={22} strokeWidth={1.8} />} title={text.noResult.title(query.trim())} body={text.noResult.body}>
          <div className="market-empty__cats">
            {categoryCounts(plugins).map(({ id }) => (
              <button key={id} className="plugin-chip" type="button" data-market-category={id} onClick={() => onCategory(id)}>{categoryName(id)}</button>
            ))}
          </div>
          <button className="plugin-btn plugin-btn--sm" type="button" data-action="market-install-file" onClick={onInstallFile}>
            <Upload size={13} strokeWidth={2.2} aria-hidden="true" />
            {text.noResult.fromFile}
          </button>
          <button className="plugin-btn plugin-btn--sm plugin-btn--ghost" type="button" onClick={openPluginDocs}>
            <ExternalLink size={13} strokeWidth={2.2} aria-hidden="true" />
            {text.noResult.buildOwn}
          </button>
        </PluginMarketEmpty>
      );
    }
    return (
      <>
        {bundleRow}
        {found.length > 0 ? (
          <section className="market-section" data-market-section="results">
            <h3 className="plugin-page__heading">{text.sections.results(found.length)}</h3>
            {grid(found)}
          </section>
        ) : null}
      </>
    );
  }

  if (category) {
    const list = sortPlugins(scopedPlugins.filter((plugin) => inCategory(plugin, category)), sort);
    const hiddenCount = scope === "curated"
      ? plugins.filter((plugin) => inCategory(plugin, category)).length - list.length
      : 0;
    return (
      <section className="market-section" data-market-section={`category:${category}`}>
        <h3 className="plugin-page__heading">{categoryName(category)}<span className="plugin-page__heading-meta">{text.sections.count(list.length)}</span></h3>
        {list.length > 0 ? grid(list) : <p className="plugin-foot">{text.sections.emptyCuratedCategory}</p>}
        {moreInAllRow(hiddenCount)}
      </section>
    );
  }

  if (sort !== "recommended") {
    const visible = includeUpdatablePlugins(plugins, scopedPlugins);
    const list = sortPlugins(visible, sort);
    const hiddenCount = scope === "curated" ? Math.max(0, plugins.length - visible.length) : 0;
    return (
      <>
        {weeklyNewRow}
        <section className="market-section" data-market-section={sort}>
          <h3 className="plugin-page__heading">{text.sort[sort]}<span className="plugin-page__heading-meta">{text.sections.count(list.length)}</span></h3>
          {list.length > 0 ? grid(list) : <p className="plugin-foot">{text.sections.emptyCuratedCategory}</p>}
          {moreInAllRow(hiddenCount)}
        </section>
      </>
    );
  }

  const allSections = browseSections(plugins, sort);
  const scopedSections = browseSections(scopedPlugins, sort);
  const { updates, owned } = allSections;
  const fresh = scopedSections.fresh;
  const hiddenFresh = scope === "curated" ? Math.max(0, allSections.fresh.length - fresh.length) : 0;
  return (
    <>
      {weeklyNewRow}
      {updates.length > 0 ? <PluginMarketUpdates updates={updates} handlers={handlers} onUpdated={onUpdated} /> : null}
      {bundleRow}
      {fresh.length > 0 ? (
        <section className="market-section" data-market-section="fresh">
          {updates.length > 0 || owned.length > 0 || shownBundles.length > 0 ? <h3 className="plugin-page__heading">{text.sections.fresh}<span className="plugin-page__heading-meta">{text.sections.count(fresh.length)}</span></h3> : null}
          {grid(fresh)}
          {moreInAllRow(hiddenFresh)}
        </section>
      ) : hiddenFresh > 0 ? (
        moreInAllRow(hiddenFresh)
      ) : (
        <p className="plugin-foot" data-market-allset>{text.sections.allInstalled}</p>
      )}
      {owned.length > 0 ? <PluginMarketInstalled plugins={owned} open={ownedOpen ?? (fresh.length === 0 && hiddenFresh === 0)} onToggle={setOwnedOpen} categoryName={categoryName} handlers={handlers} /> : null}
    </>
  );
}
