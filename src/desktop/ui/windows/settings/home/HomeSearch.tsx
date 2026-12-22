import { useRef, type KeyboardEvent } from "react";
import { Search, X } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { isImeKey } from "../../../lib/imeKey";
import { PRIMARY_KEY } from "../../../lib/shortcut/shortcut";
import type { IslandSettings } from "../../../lib/settings/types";
import { useChangedSettingsValue } from "../changed/changedContext";
import type { SettingsCategory, SettingsLink } from "../categories";
import { pagePath as pageLabel } from "../pagePath";
import { requestMarketView } from "../pluginPageHandoff";
import { SettingsMarketHits } from "../SettingsMarketHits";
import { isTitleHit } from "../settingsSearch";
import { useMarketSuggestions } from "../useMarketSuggestions";
import { useSettingsSearch } from "../useSettingsSearch";
import { HomeResults } from "./HomeResults";
import "./HomeSearch.css";

const EMPTY_PAGES = ["theme", "islandLayout", "noticeCenter", "shortcuts", "general"] as const satisfies readonly SettingsCategory[];

export function HomeSearch({ query, settings, onQueryChange, onChange, onOpenPage, onOpenRow }: {
  query: string;
  settings: IslandSettings;
  onQueryChange: (query: string) => void;
  onChange: (patch: Partial<IslandSettings>) => void;
  onOpenPage: (page: SettingsLink) => void;
  onOpenRow: (page: SettingsCategory, title: string) => void;
}) {
  const s = useTranslation().settings;
  const text = s.overview.search;
  const results = useRef<HTMLDivElement>(null);
  const { available, hidden } = useChangedSettingsValue();
  const { searching, matches, hits, used, loose, preload } = useSettingsSearch(query, { hidden });
  const pages = searching ? matches.filter((page) => page !== "overview" && available(page)) : [];
  const rows = hits.filter((hit) => available(hit.page));
  const plugins = useMarketSuggestions(query, loose ? 0 : pages.length + rows.length);
  const openPlugin = (name: string) => {
    requestMarketView({ detail: name });
    onOpenPage("pluginMarket");
  };
  const openBest = () => {
    if (rows[0] && (isTitleHit(rows[0], used) || pages.length === 0)) onOpenRow(rows[0].page, rows[0].text.title);
    else if (pages[0]) onOpenPage(pages[0]);
    else if (plugins[0]) openPlugin(plugins[0].name);
  };
  const moveTo = (step: 1 | -1) => {
    const stops = [...(results.current?.querySelectorAll<HTMLElement>(".home-results__page, .setting-line__locate") ?? [])];
    const now = stops.indexOf(document.activeElement as HTMLElement);
    const next = now + step;
    if (next < 0) results.current?.parentElement?.querySelector<HTMLInputElement>("input")?.focus();
    else stops[Math.min(next, stops.length - 1)]?.focus();
  };
  const onArrow = (event: KeyboardEvent) => {
    if (!searching || isImeKey(event) || (event.key !== "ArrowDown" && event.key !== "ArrowUp")) return;
    event.preventDefault();
    moveTo(event.key === "ArrowDown" ? 1 : -1);
  };
  return (
    <div className="home-search" onKeyDown={onArrow}>
      <div className="home-search__box">
        <Search size={17} strokeWidth={2} aria-hidden="true" />
        <input
          data-home-search=""
          type="text"
          value={query}
          placeholder={text.placeholder}
          aria-label={s.categories.search.placeholder}
          spellCheck={false}
          onFocus={preload}
          onChange={(event) => onQueryChange(event.target.value)}
          onKeyDown={(event) => {
            if (isImeKey(event)) return;
            if (event.key === "Enter" && searching) openBest();
            if (event.key === "Escape" && query) {
              event.preventDefault();
              onQueryChange("");
            }
          }}
        />
        {query ? (
          <button className="home-search__clear" type="button" aria-label={s.categories.search.clear} onClick={() => onQueryChange("")}>
            <X size={15} strokeWidth={2} aria-hidden="true" />
          </button>
        ) : (
          <kbd className="home-search__key" aria-hidden="true">{PRIMARY_KEY === "⌘" ? "⌘K" : `${PRIMARY_KEY} K`}</kbd>
        )}
      </div>
      {searching ? (
        <div className="home-results" ref={results}>
          <HomeResults key={query} pages={pages} hits={rows} settings={settings} onChange={onChange} onOpenPage={onOpenPage} onOpenRow={onOpenRow} />
          {pages.length + rows.length + plugins.length === 0 ? (
            <div className="home-results__empty">
              <p role="status">{text.empty}</p>
              <div className="home-results__pages">
                {EMPTY_PAGES.filter(available).map((page) => (
                  <button key={page} className="home-results__page" type="button" data-page={page} onClick={() => onOpenPage(page)}>{pageLabel(s.categories, page)}</button>
                ))}
                <button className="home-results__page" type="button" data-page="aboutHelp" onClick={() => onOpenPage("aboutHelp")}>{text.askGroup}</button>
              </div>
            </div>
          ) : null}
          {plugins.length > 0 ? <SettingsMarketHits plugins={plugins} onOpen={(plugin) => openPlugin(plugin.name)} /> : null}
        </div>
      ) : null}
    </div>
  );
}
