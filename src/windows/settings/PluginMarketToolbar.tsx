import type { PluginMarketScope, PluginMarketSort } from "../../i18n/sections/settings/pluginMarket";
import { SettingsSelect } from "../../components/settings/SettingsSelect";
import { useTranslation } from "../../i18n";
import type { CategoryCount } from "./pluginMarketModel";
import { PluginSearchInput } from "./PluginSearchInput";

const SORTS: readonly PluginMarketSort[] = ["recommended", "newest", "recent"];
const SCOPES: readonly PluginMarketScope[] = ["curated", "all"];

export function PluginMarketToolbar({ query, scope, category, sort, curatedCount, allCount, total, categories, categoryName, disabled = false, onQuery, onScope, onCategory, onSort }: {
  query: string;
  scope: PluginMarketScope;
  category: string | null;
  sort: PluginMarketSort;
  curatedCount: number;
  allCount: number;
  total: number;
  categories: readonly CategoryCount[];
  categoryName: (id: string) => string;
  disabled?: boolean;
  onQuery: (next: string) => void;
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
  return (
    <div className="market-toolbar">
      <div className="market-toolbar__top">
        <div className="market-toolbar__search">
          <PluginSearchInput query={query} placeholder={text.search} clearLabel={text.clearSearch} disabled={disabled} onChange={onQuery} />
        </div>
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
      </div>
      <div className="market-toolbar__row">
        <div className="market-toolbar__cats" role="group" aria-label={text.categoriesLabel}>
          {chip(null, text.allCategories, total)}
          {categories.map((item) => chip(item.id, categoryName(item.id), item.count))}
        </div>
        <SettingsSelect value={sort} ariaLabel={text.sortLabel} disabled={disabled} options={SORTS.map((value) => ({ value, label: text.sort[value] }))} onChange={onSort} />
      </div>
    </div>
  );
}
