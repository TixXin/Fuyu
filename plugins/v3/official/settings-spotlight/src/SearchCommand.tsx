import type { SettingsLayoutCategory, SettingsLayoutSearchHit } from "@fuyu/plugin-base";
import { useId, useMemo, useRef, useState } from "react";
import { buildSearchItems, nextCursor, type SectionKey } from "./model.ts";
import type { SpotlightText } from "./text.ts";

const MAX_HITS = 9;

function SearchIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <circle cx="11" cy="11" r="8" />
      <path d="m21 21-4.3-4.3" />
    </svg>
  );
}

export function SearchCommand({
  categories,
  isMacOS,
  text,
  groupName,
  search,
  onSelectCategory,
  onFocusRow,
}: {
  categories: readonly SettingsLayoutCategory[];
  isMacOS: boolean;
  text: SpotlightText;
  groupName: (key: SectionKey) => string;
  search: (query: string) => readonly SettingsLayoutSearchHit[];
  onSelectCategory: (id: string) => void;
  onFocusRow: (page: string, title: string) => void;
}) {
  const listId = useId();
  const wrapRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState("");
  const [cursor, setCursor] = useState(0);
  const [open, setOpen] = useState(false);

  const searching = query.trim() !== "";
  const showDropdown = searching && open;
  const items = useMemo(() => {
    if (!searching) return [];
    return buildSearchItems(query, categories, search(query), MAX_HITS);
  }, [categories, query, search, searching]);
  const activeCursor = Math.min(cursor, Math.max(items.length - 1, 0));

  const pick = (index: number) => {
    const item = items[index];
    if (!item) return;
    setQuery("");
    setOpen(false);
    inputRef.current?.blur();
    if (item.kind === "page") {
      onSelectCategory(item.category.id);
      return;
    }
    onFocusRow(item.hit.page, item.hit.title);
  };

  return (
    <div
      className="fuyu-sp__search-wrap"
      ref={wrapRef}
      onBlur={(event) => {
        if (!wrapRef.current?.contains(event.relatedTarget as Node | null)) {
          setOpen(false);
        }
      }}
    >
      <div className="fuyu-sp__search">
        <SearchIcon />
        <input
          ref={inputRef}
          data-settings-search
          type="text"
          value={query}
          placeholder={text.searchPlaceholder}
          aria-label={text.searchPlaceholder}
          role="combobox"
          aria-expanded={showDropdown}
          aria-controls={listId}
          aria-activedescendant={showDropdown && items.length > 0 ? `${listId}-${activeCursor}` : undefined}
          onFocus={() => {
            if (searching) setOpen(true);
          }}
          onChange={(event) => {
            setQuery(event.currentTarget.value);
            setCursor(0);
            setOpen(true);
          }}
          onKeyDown={(event) => {
            if (event.key === "Escape") {
              event.preventDefault();
              event.stopPropagation();
              if (searching) {
                setQuery("");
                setOpen(false);
              } else {
                event.currentTarget.blur();
              }
            } else if (event.key === "ArrowDown") {
              event.preventDefault();
              if (searching) setOpen(true);
              setCursor(nextCursor(activeCursor, 1, items.length));
            } else if (event.key === "ArrowUp") {
              event.preventDefault();
              if (searching) setOpen(true);
              setCursor(nextCursor(activeCursor, -1, items.length));
            } else if (event.key === "Enter" && items.length > 0) {
              event.preventDefault();
              pick(activeCursor);
            }
          }}
        />
        {searching ? (
          <button
            type="button"
            className="fuyu-sp__clear"
            aria-label={text.clearSearch}
            onClick={() => {
              setQuery("");
              setOpen(false);
              inputRef.current?.focus();
            }}
          >
            ×
          </button>
        ) : (
          <kbd className="fuyu-sp__kbd" aria-hidden="true">{text.shortcutHint(isMacOS)}</kbd>
        )}
      </div>

      {showDropdown && (
        <div
          className="fuyu-sp__hits"
          id={listId}
          role="listbox"
          aria-label={text.searchPlaceholder}
          onMouseDown={(event) => event.preventDefault()}
        >
          {items.length === 0 ? (
            <p className="fuyu-sp__empty">{text.noResults}</p>
          ) : (
            items.map((item, index) => {
              const active = index === activeCursor;
              if (item.kind === "page") {
                const Icon = item.category.icon;
                const pageGroup = item.category.group ? groupName(item.category.group) : "";
                return (
                  <button
                    key={`page:${item.category.id}`}
                    id={`${listId}-${index}`}
                    type="button"
                    role="option"
                    aria-selected={active}
                    className={active ? "fuyu-sp__hit fuyu-sp__hit--active" : "fuyu-sp__hit"}
                    onPointerMove={() => setCursor(index)}
                    onClick={() => pick(index)}
                  >
                    <span className="fuyu-sp__hit-row">
                      <span className="fuyu-sp__hit-icon" aria-hidden="true">
                        <Icon size={13} strokeWidth={2} />
                      </span>
                      <strong>{item.category.entryLabel ?? item.category.label}</strong>
                      <span className="fuyu-sp__hit-badge">{text.pageBadge}</span>
                    </span>
                    {pageGroup && <small>{pageGroup}</small>}
                  </button>
                );
              }
              const { hit } = item;
              return (
                <button
                  key={`row:${hit.page}:${hit.group ?? ""}:${hit.title}`}
                  id={`${listId}-${index}`}
                  type="button"
                  role="option"
                  aria-selected={active}
                  className={active ? "fuyu-sp__hit fuyu-sp__hit--active" : "fuyu-sp__hit"}
                  onPointerMove={() => setCursor(index)}
                  onClick={() => pick(index)}
                >
                  <strong>{hit.title}</strong>
                  <small>{hit.pageLabel}{hit.group ? ` · ${hit.group}` : ""}</small>
                  {hit.hint && <span className="fuyu-sp__hit-hint">{hit.hint}</span>}
                </button>
              );
            })
          )}
          <div className="fuyu-sp__hits-foot" aria-hidden="true">{text.searchFooter}</div>
        </div>
      )}
    </div>
  );
}
