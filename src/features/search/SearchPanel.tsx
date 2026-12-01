import { useCallback, useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Search, X } from "lucide-react";
import { useLocale, useTranslation } from "../../i18n";
import { SearchIcon } from "./SearchIcon";
import { useSearchResults } from "./useSearchResults.ts";
import { useSearchRun } from "./useSearchRun.ts";
import "../../components/list/IslandList.css";
import "./SearchPanel.css";

type SearchPanelProps = {
  visible: boolean;
  openedAt: number;
  query: string;
  collapse: () => void;
  openPage: (page: string) => void;
};

export function SearchPanel({ visible, openedAt, query, collapse, openPage }: SearchPanelProps) {
  const t = useTranslation().search;
  const { locale } = useLocale();
  const [text, setText] = useState("");
  const [selected, setSelected] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const reset = useCallback(() => {
    setText("");
    setSelected(0);
  }, []);
  const { run, usage, message, setMessage } = useSearchRun({ locale, collapse, openPage, reset });
  const { input, sources, results, pending, unavailable } = useSearchResults({ active: visible, openedAt, text, locale, usage });

  useEffect(() => {
    if (!visible || !query) return;
    setText(query);
    setSelected(0);
  }, [visible, openedAt, query]);

  useEffect(() => {
    if (!visible) return;
    inputRef.current?.focus();
    const frame = window.requestAnimationFrame(() => inputRef.current?.focus());
    return () => window.cancelAnimationFrame(frame);
  }, [visible, openedAt]);

  const current = results.length > 0 ? Math.min(selected, results.length - 1) : -1;
  const scope = input.source ? sources.find((source) => source.id === input.source) : null;
  const labelOf = (id: string) => sources.find((source) => source.id === id)?.label[locale] ?? id;

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.nativeEvent.isComposing) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (results.length === 0) return;
      const step = event.key === "ArrowDown" ? 1 : -1;
      setSelected((current + step + results.length) % results.length);
    } else if (event.key === "Enter") {
      event.preventDefault();
      if (current >= 0) void run(results[current], input.text);
    } else if (event.key === "Escape" && text) {
      event.preventDefault();
      reset();
      setMessage(null);
    }
  };

  const status = unavailable
    ? t.unavailable
    : message ?? (results.length > 0 ? null : input.text ? (pending ? t.searching : t.noResults(input.text)) : t.idle);

  return (
    <div className="island-list-page search-panel">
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
            setSelected(0);
            setMessage(null);
          }}
          onKeyDown={onKeyDown}
        />
        {text && (
          <button className="search-panel__clear" type="button" aria-label={t.clear} onClick={() => { reset(); inputRef.current?.focus(); }}>
            <X size={14} strokeWidth={1.8} absoluteStrokeWidth aria-hidden="true" />
          </button>
        )}
      </label>
      {!input.text && !input.itemKeyword && results.length > 0 && <div className="search-panel__heading">{t.recent}</div>}
      <ul className="search-panel__list" id="search-panel-results" role="listbox" aria-label={t.results}>
        {results.map((entry, index) => (
          <li
            key={`${entry.source}\u0000${entry.id}`}
            id={`search-result-${index}`}
            className={`search-panel__row${index === current ? " search-panel__row--selected" : ""}`}
            role="option"
            aria-selected={index === current}
            onMouseMove={() => index !== current && setSelected(index)}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => void run(entry, input.text)}
          >
            <SearchIcon icon={entry.icon} fallback={sources.find((source) => source.id === entry.source)?.icon} />
            <span className="search-panel__text">
              <span className="search-panel__title">{entry.title}</span>
              {entry.subtitle && <span className="search-panel__subtitle">{entry.subtitle}</span>}
            </span>
            <span className="search-panel__source">{labelOf(entry.source)}</span>
          </li>
        ))}
      </ul>
      {status && <p className={`search-panel__status${message && !unavailable ? " search-panel__status--message" : ""}`} role="status">{status}</p>}
      <p className="search-panel__hint">{t.hint}</p>
    </div>
  );
}

