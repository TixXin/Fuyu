import { useId, useState } from "react";
import { Search, X } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { isImeKey } from "../../../lib/imeKey";
import type { SettingsCategory } from "../categories";
import { pageLabel } from "./pageTitle";
import { useLayoutSearch } from "./useLayoutSearch";

const MAX_SHOWN = 8;

export function SearchBox({ available, hidden, onOpen }: { available: (page: SettingsCategory) => boolean; hidden?: ReadonlySet<SettingsCategory>; onOpen: (page: SettingsCategory, title: string) => void }) {
  const s = useTranslation().settings;
  const id = useId();
  const [query, setQuery] = useState("");
  const [cursor, setCursor] = useState(0);
  const hits = useLayoutSearch(query, available, hidden).slice(0, MAX_SHOWN);
  const searching = query.trim() !== "";
  const active = Math.min(cursor, Math.max(hits.length - 1, 0));
  const pick = (index: number) => {
    const hit = hits[index];
    if (!hit) return;
    onOpen(hit.page, hit.title);
    setQuery("");
  };
  return (
    <div className="isf-search">
      <Search size={13} aria-hidden="true" />
      <input
        data-settings-search
        value={query}
        placeholder={s.categories.search.placeholder}
        aria-label={s.categories.search.placeholder}
        role="combobox"
        aria-expanded={searching}
        aria-controls={`${id}-list`}
        aria-activedescendant={searching && hits.length > 0 ? `${id}-${active}` : undefined}
        onChange={(event) => {
          setQuery(event.currentTarget.value);
          setCursor(0);
        }}
        onKeyDown={(event) => {
          if (isImeKey(event)) return;
          if (event.key === "Escape" && searching) {
            event.stopPropagation();
            event.preventDefault();
            setQuery("");
          } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            event.preventDefault();
            if (hits.length > 0) setCursor((active + (event.key === "ArrowDown" ? 1 : hits.length - 1)) % hits.length);
          } else if (event.key === "Enter") {
            event.preventDefault();
            pick(active);
          }
        }}
      />
      {searching && (
        <button className="isf-search__clear" type="button" aria-label={s.categories.search.clear} onClick={() => setQuery("")}>
          <X size={12} aria-hidden="true" />
        </button>
      )}
      {searching && (
        <div className="isf-search__list" id={`${id}-list`} role="listbox" aria-label={s.categories.search.placeholder}>
          {hits.length === 0 && <p className="isf-search__empty">{s.categories.search.empty}</p>}
          {hits.map((hit, index) => (
            <button
              key={`${hit.page}/${hit.group}/${hit.title}`}
              id={`${id}-${index}`}
              className={`isf-search__hit${index === active ? " isf-search__hit--active" : ""}`}
              type="button"
              role="option"
              aria-selected={index === active}
              tabIndex={-1}
              onPointerMove={() => setCursor(index)}
              onClick={() => pick(index)}
            >
              <strong>{hit.title}</strong>
              <small>{pageLabel(s.categories, hit.page)}{hit.group ? ` · ${hit.group}` : ""}</small>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
