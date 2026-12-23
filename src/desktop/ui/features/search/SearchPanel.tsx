import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type MouseEvent } from "react";
import { Pin, Search, X } from "lucide-react";
import { useLocale, useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform";
import { CommandViewPanel } from "./command-view/CommandViewPanel";
import { SearchContextMenu, type SearchMenuAction } from "./SearchContextMenu";
import { SearchFallbackRows, SearchFallbackToggle } from "./SearchFallbackList";
import { SearchIcon } from "./SearchIcon";
import { SearchPinnedShelf } from "./SearchPinnedShelf";
import { canPinAsFallback } from "./fallbacks.ts";
import type { MarketFocusTarget } from "./marketTarget.ts";
import { usageKey, type RankedEntry } from "./match.ts";
import { pinShortcutIndex, type PinnedSearchItem } from "./pins.ts";
import { FIRST_ROW, rowAt, selectedRow } from "./selection.ts";
import { useSearchFallbacks } from "./useSearchFallbacks.ts";
import { useSearchPins } from "./useSearchPins.ts";
import { useSearchResults } from "./useSearchResults.ts";
import { useSearchRun } from "./useSearchRun.ts";
import { useSearchViews } from "./useSearchViews.ts";
import "../../components/list/IslandList.css";
import "./SearchPanel.css";
import { isImeKey } from "../../lib/imeKey";

type SearchPanelProps = {
  visible: boolean;
  openedAt: number;
  query: string;
  collapse: () => void;
  openPage: (page: string) => void;
  openMarket?: (target?: MarketFocusTarget) => void;
};

type MenuState = {
  x: number;
  y: number;
  actions: SearchMenuAction[];
};

const MENU_WIDTH_ESTIMATE = 160;
const MENU_HEIGHT_ESTIMATE = 132;

export function SearchPanel({ visible, openedAt, query, collapse: collapseIsland, openPage, openMarket }: SearchPanelProps) {
  const shown = useRef(visible);
  useLayoutEffect(() => {
    shown.current = visible;
  }, [visible]);
  const collapse = useCallback(() => {
    if (shown.current) collapseIsland();
  }, [collapseIsland]);
  const t = useTranslation().search;
  const { locale } = useLocale();
  const [text, setText] = useState("");
  const [selected, setSelected] = useState(FIRST_ROW);
  const [menu, setMenu] = useState<MenuState | null>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const reset = useCallback(() => {
    setText("");
    setSelected(FIRST_ROW);
    setMenu(null);
  }, []);
  const owners = useRef<ReadonlyMap<string, string | null>>(new Map());
  const ownerOf = useCallback((source: string) => owners.current.get(source) ?? null, []);
  const { run, remember, usage, message, setMessage } = useSearchRun({ locale, collapse, openPage, reset, ownerOf });
  const { input, sources, catalog, results, pending, unavailable } = useSearchResults({ active: visible, openedAt, text, locale, usage });
  owners.current = new Map(sources.map((source) => [source.id, source.plugin ?? null]));
  const { pins, has: isEntryPinned, unpin, toggle: togglePin, move: movePin } = useSearchPins(catalog);
  const focusInput = useCallback(() => window.requestAnimationFrame(() => inputRef.current?.focus()), []);
  const views = useSearchViews({ visible, openedAt, locale, collapse, openPage, setMessage, remember, resetSearch: reset, onExit: focusInput });
  const viewOpen = views.stack.top !== null;
  const fallbacks = useSearchFallbacks({
    query: input.text,
    commandItems: views.fallbackItems,
    showCommands: results.length === 0 && !pending,
    runCommand: views.runCommand,
    scoped: input.source !== null || input.itemKeyword !== null,
    unavailable,
    collapse,
    openPage,
    openMarket,
    reset,
    runEntry: run,
    setMessage,
  });

  const executeEntry = useCallback(
    (entry: Pick<RankedEntry, "source" | "id" | "title">, runText: string) => {
      if (fallbacks.runMarketEntry(entry) || views.openEntry(entry)) return;
      void run(entry, runText);
    },
    [fallbacks, run, views],
  );

  useEffect(() => {
    if (!visible || !query) return;
    setText(query);
    setSelected(FIRST_ROW);
    setMenu(null);
  }, [visible, openedAt, query]);

  useEffect(() => {
    if (!visible) return;
    inputRef.current?.focus();
    const frame = window.requestAnimationFrame(() => inputRef.current?.focus());
    return () => window.cancelAnimationFrame(frame);
  }, [visible, openedAt]);

  useEffect(() => {
    if (!visible || pins.length === 0 || viewOpen) return;
    const handleKeyDown = (event: globalThis.KeyboardEvent) => {
      const panel = panelRef.current;
      if (event.target instanceof Element) {
        const nearest = event.target.closest(".search-panel");
        if (nearest && nearest !== panel) return;
      }
      const slot = pinShortcutIndex(event, isMacOS);
      if (slot === null || slot >= pins.length) return;
      event.preventDefault();
      event.stopPropagation();
      setMenu(null);
      executeEntry(pins[slot], "");
    };
    window.addEventListener("keydown", handleKeyDown, true);
    return () => window.removeEventListener("keydown", handleKeyDown, true);
  }, [visible, pins, executeEntry, viewOpen]);

  const rowKeys = [...results.map((entry) => usageKey(entry.source, entry.id)), ...fallbacks.rows.map((row) => row.key)];
  const totalRows = rowKeys.length;
  const current = selectedRow(selected, rowKeys);
  const selectRow = (index: number) => setSelected(rowAt(rowKeys, index));
  const scope = input.source ? sources.find((source) => source.id === input.source) : null;
  const labelOf = (id: string) => sources.find((source) => source.id === id)?.label[locale] ?? id;
  const emptyInput = !input.text && !input.itemKeyword && !input.source;

  const handleTogglePin = useCallback((entry: RankedEntry) => {
    const outcome = togglePin(entry);
    if (outcome === "full") setMessage(t.pinFull);
    else setMessage(null);
  }, [setMessage, t.pinFull, togglePin]);

  const openMenuAt = useCallback((event: MouseEvent, actions: SearchMenuAction[]) => {
    event.preventDefault();
    event.stopPropagation();
    const rect = panelRef.current?.getBoundingClientRect();
    const rawX = rect ? event.clientX - rect.left : 12;
    const rawY = rect ? event.clientY - rect.top : 44;
    const maxX = rect ? Math.max(8, rect.width - MENU_WIDTH_ESTIMATE) : rawX;
    const maxY = rect ? Math.max(8, rect.height - MENU_HEIGHT_ESTIMATE) : rawY;
    setMenu({
      x: Math.max(8, Math.min(rawX, maxX)),
      y: Math.max(8, Math.min(rawY, maxY)),
      actions,
    });
  }, []);

  const openRowMenu = useCallback((event: MouseEvent, entry: RankedEntry) => {
    const pinned = isEntryPinned(entry);
    openMenuAt(event, [
      { id: "run", label: t.runAction, onSelect: () => executeEntry(entry, input.text) },
      { id: pinned ? "unpin" : "pin", label: pinned ? t.unpin : t.pin, onSelect: () => handleTogglePin(entry) },
    ]);
  }, [executeEntry, handleTogglePin, input.text, isEntryPinned, openMenuAt, t.pin, t.runAction, t.unpin]);

  const openPinMenu = useCallback((event: MouseEvent, item: PinnedSearchItem, index: number) => {
    const actions: SearchMenuAction[] = [
      { id: "run", label: t.runAction, onSelect: () => executeEntry(item, "") },
    ];
    if (index > 0) actions.push({ id: "move-left", label: t.moveLeft, onSelect: () => movePin(index, index - 1) });
    if (index < pins.length - 1) actions.push({ id: "move-right", label: t.moveRight, onSelect: () => movePin(index, index + 1) });
    actions.push({ id: "unpin", label: t.unpin, onSelect: () => unpin(item) });
    openMenuAt(event, actions);
  }, [executeEntry, movePin, openMenuAt, pins.length, t.moveLeft, t.moveRight, t.runAction, t.unpin, unpin]);

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (isImeKey(event)) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (totalRows === 0) return;
      const step = event.key === "ArrowDown" ? 1 : -1;
      selectRow((current + step + totalRows) % totalRows);
    } else if (event.key === "Enter") {
      event.preventDefault();
      if (current >= 0 && current < results.length) {
        executeEntry(results[current], input.text);
      } else if (current >= results.length && current < totalRows) {
        void fallbacks.runFallback(fallbacks.rows[current - results.length]);
      }
    } else if (event.altKey && !event.ctrlKey && !event.metaKey && event.key.toLowerCase() === "f") {
      if (current >= 0 && current < results.length && canPinAsFallback(results[current])) {
        event.preventDefault();
        fallbacks.toggleEntry(results[current]);
      } else if (current >= results.length && current < totalRows) {
        event.preventDefault();
        fallbacks.remove(fallbacks.rows[current - results.length]);
      }
    } else if (event.key === "Escape" && text) {
      event.preventDefault();
      reset();
      setMessage(null);
    }
  };

  const status = unavailable
    ? t.unavailable
    : message ?? (results.length > 0 ? null : input.text ? (pending ? t.searching : t.noResults(input.text)) : pins.length > 0 ? null : t.idle);

  if (viewOpen) {
    return (
      <div ref={panelRef} className="island-list-page search-panel">
        <CommandViewPanel stack={views.stack} locale={locale} message={message} setMessage={setMessage} />
      </div>
    );
  }

  return (
    <div ref={panelRef} className="island-list-page search-panel">
      <label className="search-panel__bar">
        <Search className="search-panel__lead" size={15} strokeWidth={1.8} absoluteStrokeWidth aria-hidden="true" />
        {scope && <span className="search-panel__scope">{t.scopedTo(scope.label[locale])}</span>}
        <input
          ref={inputRef}
          className="search-panel__input"
          type="text"
          value={text}
          placeholder={t.placeholder}
          aria-label={t.inputLabel}
          aria-controls="search-panel-results"
          aria-activedescendant={current >= 0 ? `search-result-${current}` : undefined}
          spellCheck={false}
          autoComplete="off"
          onChange={(event) => {
            setText(event.target.value);
            setSelected(FIRST_ROW);
            setMessage(null);
            setMenu(null);
          }}
          onKeyDown={onKeyDown}
        />
        {text && (
          <button className="search-panel__clear" type="button" aria-label={t.clear} onClick={() => { reset(); inputRef.current?.focus(); }}>
            <X size={14} strokeWidth={1.8} absoluteStrokeWidth aria-hidden="true" />
          </button>
        )}
      </label>
      {emptyInput && (
        <SearchPinnedShelf
          pins={pins}
          sources={sources}
          onRun={(item) => executeEntry(item, "")}
          onUnpin={unpin}
          onMove={movePin}
          onContextMenu={openPinMenu}
        />
      )}
      {!input.text && !input.itemKeyword && results.length > 0 && <div className="search-panel__heading">{t.recent}</div>}
      <ul className="search-panel__list" id="search-panel-results" role="listbox" aria-label={t.results}>
        {results.map((entry, index) => {
          const pinned = isEntryPinned(entry);
          return (
            <li
              key={`${entry.source}\u0000${entry.id}`}
              id={`search-result-${index}`}
              className={`search-panel__row${index === current ? " search-panel__row--selected" : ""}`}
              role="option"
              aria-selected={index === current}
              onMouseMove={() => index !== current && selectRow(index)}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => executeEntry(entry, input.text)}
              onContextMenu={(event) => openRowMenu(event, entry)}
            >
              <SearchIcon icon={entry.icon} fallback={sources.find((source) => source.id === entry.source)?.icon} />
              <span className="search-panel__text">
                <span className="search-panel__title">{entry.title}</span>
                {entry.subtitle && <span className="search-panel__subtitle">{entry.subtitle}</span>}
              </span>
              <span className="search-panel__source">{labelOf(entry.source)}</span>
              {canPinAsFallback(entry) && (
                <SearchFallbackToggle active={fallbacks.isEntryFallback(entry)} onToggle={() => fallbacks.toggleEntry(entry)} />
              )}
              <button
                className={`search-panel__pin${pinned ? " search-panel__pin--active" : ""}`}
                type="button"
                aria-label={pinned ? `${t.unpin} ${entry.title}` : `${t.pin} ${entry.title}`}
                aria-pressed={pinned}
                title={pinned ? t.unpin : t.pin}
                onMouseDown={(event) => event.preventDefault()}
                onClick={(event) => {
                  event.stopPropagation();
                  handleTogglePin(entry);
                }}
              >
                <Pin size={12} strokeWidth={1.9} absoluteStrokeWidth aria-hidden="true" />
              </button>
            </li>
          );
        })}
        <SearchFallbackRows
          rows={fallbacks.rows}
          offset={results.length}
          selectedIndex={current}
          hasPrimary={results.length > 0}
          onSelect={selectRow}
          onRun={(row) => void fallbacks.runFallback(row)}
          onRemove={fallbacks.remove}
        />
      </ul>
      {status && (
        <p className={`search-panel__status${message && !unavailable ? " search-panel__status--message" : ""}`} role="status">
          {status}
          {!unavailable && !pending && results.length === 0 && input.text && !input.source && !input.itemKeyword && fallbacks.items.length === 0 && (
            <button className="search-fallback__restore" type="button" onClick={fallbacks.restoreDefaults}>
              {t.restoreFallbacks}
            </button>
          )}
        </p>
      )}
      <p className="search-panel__hint">{t.hint}</p>
      {menu && <SearchContextMenu x={menu.x} y={menu.y} actions={menu.actions} onClose={() => setMenu(null)} />}
    </div>
  );
}
