import type { PluginMarketScope, PluginMarketSort, PluginMarketSurface } from "../../i18n/sections/settings/pluginMarket";
import { ACTIONS_CATEGORY } from "../../features/actions/settings/market/actionMarketModel";
import { SettingsSelect } from "../../components/settings/SettingsSelect";
import { useTranslation } from "../../i18n";
import type { CategoryCount } from "./pluginMarketModel";
import { PluginSearchInput } from "./PluginSearchInput";

const SORTS: readonly PluginMarketSort[] = ["recommended", "newest", "recent"];
const SCOPES: readonly PluginMarketScope[] = ["curated", "all"];
const SURFACES: readonly PluginMarketSurface[] = ["island", "desktop-widget", "actions"];

export function PluginMarketToolbar({ query, surface, scope, category, sort, surfaceCounts, curatedCount, allCount, total, categories, categoryName, disabled = false, onQuery, onSurface, onScope, onCategory, onSort }: {
  query: string;
  surface: PluginMarketSurface;
  scope: PluginMarketScope;
  category: string | null;
  sort: PluginMarketSort;
  surfaceCounts: Record<PluginMarketSurface, number>;
  curatedCount: number;
  allCount: number;
  total: number;
  categories: readonly CategoryCount[];
  categoryName: (id: string) => string;
  disabled?: boolean;
  onQuery: (next: string) => void;
  onSurface: (next: PluginMarketSurface) => void;
  onScope: (next: PluginMarketScope) => void;
  onCategory: (next: string | null) => void;
  onSort: (next: PluginMarketSort) => void;
}) {
  const text = useTranslation().settings.pluginHost.marketPage;
  const scopeCount = (id: PluginMarketScope) => (id === "curated" ? curatedCount : allCount);
  const chip = (id: string | null, label: string, count: number) => (
    <button key={id ?? "all"} className="plugin-chip" type="button" aria-pressed={!query && category === id} disabled={disabled} data-market-category={id ?? "all"} onClick={() => onCategory(id)}>
      {label}
      <span className="plugin-chip__count">{count}</span>
    </button>
  );
  const visibleSurfaces = SURFACES.filter((id) => id !== "actions" || surfaceCounts.actions > 0 || surface === "actions");
  return (
    <div className="market-toolbar">
      <div className="market-surfaces" role="tablist" aria-label={text.surfacesLabel}>
        {visibleSurfaces.map((id) => (
          <button
            key={id}
            className="market-surface__btn"
            type="button"
            role="tab"
            aria-selected={surface === id}
            disabled={disabled}
            data-market-surface={id}
            data-market-category={id === "actions" ? ACTIONS_CATEGORY : undefined}
            title={text.surfaceHint[id]}
            onClick={() => onSurface(id)}
          >
            <span>{text.surfaces[id]}</span>
            <span className="market-scope__count">{surfaceCounts[id]}</span>
          </button>
        ))}
      </div>
      <div className="market-toolbar__top">
        <div className="market-toolbar__search">
          <PluginSearchInput query={query} placeholder={text.search} clearLabel={text.clearSearch} disabled={disabled} onChange={onQuery} />
        </div>
        {surface !== "actions" ? (
          <div className="market-scope" role="group" aria-label={text.scopeLabel}>
            {SCOPES.map((id) => (
              <button
                key={id}
                className="market-scope__btn"
                type="button"
                aria-pressed={scope === id}
                disabled={disabled}
                data-market-scope={id}
                title={text.scopeHint[id]}
                onClick={() => onScope(id)}
              >
                <span>{text.scope[id]}</span>
                <span className="market-scope__count">{scopeCount(id)}</span>
              </button>
            ))}
          </div>
        ) : null}
      </div>
      <div className="market-toolbar__row">
        {surface !== "actions" ? (
          <div className="market-toolbar__cats" role="group" aria-label={text.categoriesLabel}>
            {chip(null, text.allCategories, total)}
            {categories.map((item) => chip(item.id, categoryName(item.id), item.count))}
          </div>
        ) : <div className="market-toolbar__cats" />}
        <SettingsSelect value={sort} ariaLabel={text.sortLabel} disabled={disabled} options={SORTS.map((value) => ({ value, label: text.sort[value] }))} onChange={onSort} />
      </div>
    </div>
  );
}
