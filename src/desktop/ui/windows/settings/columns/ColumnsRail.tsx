import type { ReactNode } from "react";
import { Bell, Bot, Info, Keyboard, LayoutGrid, ListRestart, RectangleHorizontal, Search, SlidersHorizontal, X, type LucideIcon } from "lucide-react";
import { useTranslation } from "../../../i18n";
import type { ColumnsArea, ColumnsAreaId } from "./columnsNav";

const AREA_ICONS: Record<ColumnsAreaId, LucideIcon> = {
  features: LayoutGrid,
  island: RectangleHorizontal,
  ai: Bot,
  notify: Bell,
  shortcuts: Keyboard,
  general: SlidersHorizontal,
  about: Info,
};

export function ColumnsRail({ areas, active, compact, query, changedCount, unreadAreas, layoutSwitch, onQuery, onArea, onChanged, onOpenSearch }: {
  areas: readonly ColumnsArea[];
  active: ColumnsAreaId | null;
  compact: boolean;
  query: string;
  changedCount: number;
  unreadAreas: ReadonlySet<ColumnsAreaId>;
  layoutSwitch: ReactNode;
  onQuery: (query: string) => void;
  onArea: (area: ColumnsArea) => void;
  onChanged: () => void;
  onOpenSearch: () => void;
}) {
  const s = useTranslation().settings;
  const text = s.layoutNav;
  const item = (area: ColumnsArea) => {
    const Icon = AREA_ICONS[area.id];
    const label = text.columns.areas[area.id];
    return (
      <button
        key={area.id}
        className={`cols-rail__item${area.id === active ? " cols-rail__item--active" : ""}`}
        type="button"
        data-area={area.id}
        aria-current={area.id === active ? "true" : undefined}
        aria-label={compact ? label : undefined}
        title={compact ? label : undefined}
        onClick={() => onArea(area)}
      >
        <Icon size={17} strokeWidth={1.8} aria-hidden="true" />
        {compact ? null : <span>{label}</span>}
        {unreadAreas.has(area.id) ? <i className="cols-rail__dot" aria-label={s.categories.whatsNew.badge} /> : null}
      </button>
    );
  };
  return (
    <aside className="cols-rail" data-tauri-drag-region>
      {compact ? (
        <button className="cols-rail__item cols-rail__find" type="button" aria-label={s.categories.search.placeholder} title={s.categories.search.placeholder} onClick={onOpenSearch}>
          <Search size={17} strokeWidth={1.8} aria-hidden="true" />
        </button>
      ) : (
        <label className="cols-search">
          <Search size={14} aria-hidden="true" />
          <input
            data-settings-search
            value={query}
            placeholder={s.categories.search.placeholder}
            aria-label={s.categories.search.placeholder}
            onChange={(event) => onQuery(event.currentTarget.value)}
            onKeyDown={(event) => {
              if (event.key !== "Escape" || query === "") return;
              event.stopPropagation();
              event.preventDefault();
              onQuery("");
            }}
          />
          {query ? (
            <button type="button" aria-label={s.categories.search.clear} onClick={() => onQuery("")}>
              <X size={12} aria-hidden="true" />
            </button>
          ) : null}
        </label>
      )}
      <nav className="cols-rail__areas" aria-label={text.columns.areasLabel}>
        {areas.filter((area) => !area.footer).map(item)}
      </nav>
      <div className="cols-rail__foot">
        {changedCount > 0 ? (
          <button className="cols-rail__changed" type="button" data-columns-changed aria-label={text.changedCount(changedCount)} title={compact ? text.changedCount(changedCount) : undefined} onClick={onChanged}>
            <ListRestart size={14} strokeWidth={1.8} aria-hidden="true" />
            {compact ? <span>{changedCount}</span> : <span>{text.changedCount(changedCount)}</span>}
          </button>
        ) : null}
        {compact ? null : <div className="cols-rail__switch">{layoutSwitch}</div>}
        {areas.filter((area) => area.footer).map(item)}
      </div>
    </aside>
  );
}
