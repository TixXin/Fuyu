import { Star, X } from "lucide-react";
import { useTranslation } from "../../i18n";
import { SearchIcon } from "./SearchIcon";
import type { FallbackRow } from "./fallbacks.ts";
import "./SearchFallbackList.css";

type FallbackButtonProps = {
  active: boolean;
  onToggle: () => void;
};

export function SearchFallbackToggle({ active, onToggle }: FallbackButtonProps) {
  const t = useTranslation().search;
  const label = active ? t.removeFallback : t.addFallback;
  return (
    <button
      className={`search-fallback__action${active ? " search-fallback__action--active" : ""}`}
      type="button"
      title={label}
      aria-label={label}
      onMouseDown={(event) => event.preventDefault()}
      onClick={(event) => {
        event.stopPropagation();
        onToggle();
      }}
    >
      <Star size={12} strokeWidth={1.9} absoluteStrokeWidth fill={active ? "currentColor" : "none"} aria-hidden="true" />
    </button>
  );
}

type FallbackRowsProps = {
  rows: readonly FallbackRow[];
  offset: number;
  selectedIndex: number;
  hasPrimary: boolean;
  onSelect: (index: number) => void;
  onRun: (row: FallbackRow) => void;
  onRemove: (row: FallbackRow) => void;
};

export function SearchFallbackRows({
  rows,
  offset,
  selectedIndex,
  hasPrimary,
  onSelect,
  onRun,
  onRemove,
}: FallbackRowsProps) {
  const t = useTranslation().search;
  if (rows.length === 0) return null;
  return (
    <>
      <li className="search-fallback__heading" role="presentation">
        {hasPrimary ? t.fallbackHeading : t.fallbackEmptyHeading}
      </li>
      {rows.map((row, localIndex) => {
        const index = offset + localIndex;
        const selected = index === selectedIndex;
        return (
          <li
            key={`fallback\u0000${row.key}`}
            id={`search-result-${index}`}
            className={`search-panel__row search-fallback__row${selected ? " search-panel__row--selected" : ""}`}
            role="option"
            aria-selected={selected}
            onMouseMove={() => index !== selectedIndex && onSelect(index)}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => onRun(row)}
          >
            <SearchIcon icon={row.icon} />
            <span className="search-panel__text">
              <span className="search-panel__title">{row.title}</span>
              {row.subtitle && <span className="search-panel__subtitle">{row.subtitle}</span>}
            </span>
            <span className="search-panel__source">{row.badge}</span>
            {row.item.kind !== "command" && <button
              className="search-fallback__action"
              type="button"
              title={t.removeFallback}
              aria-label={t.removeFallback}
              onMouseDown={(event) => event.preventDefault()}
              onClick={(event) => {
                event.stopPropagation();
                onRemove(row);
              }}
            >
              <X size={12} strokeWidth={1.9} absoluteStrokeWidth aria-hidden="true" />
            </button>}
          </li>
        );
      })}
    </>
  );
}
