import type { ReactNode } from "react";
import { Bell, Bot, Compass, Info, Keyboard, LayoutGrid, ListRestart, RectangleHorizontal, Search, SlidersHorizontal, X, type LucideIcon } from "lucide-react";
import { useTranslation } from "../../../i18n";
import type { SevenEntry, SevenEntryId } from "./sevenNav";

const ENTRY_ICONS: Record<SevenEntryId, LucideIcon> = {
  overview: Compass,
  desktop: RectangleHorizontal,
  modules: LayoutGrid,
  ai: Bot,
  notify: Bell,
  shortcuts: Keyboard,
  system: SlidersHorizontal,
  about: Info,
};

export function SevenRail({
  entries,
  active,
  compact,
  query,
  changedCount,
  modulesSummary,
  unreadEntries,
  layoutSwitch,
  onQuery,
  onEntry,
  onChanged,
  onOpenSearch,
}: {
  entries: readonly SevenEntry[];
  active: SevenEntryId | null;
  compact: boolean;
  query: string;
  changedCount: number;
  modulesSummary: { on: number; total: number };
  unreadEntries: ReadonlySet<SevenEntryId>;
  layoutSwitch: ReactNode;
  onQuery: (query: string) => void;
  onEntry: (entry: SevenEntry) => void;
  onChanged: () => void;
  onOpenSearch: () => void;
}) {
  const s = useTranslation().settings;
  const text = s.layoutNav;
  const aboutEntry = entries.find((entry) => entry.footer);
  const aboutActive = aboutEntry ? aboutEntry.id === active : false;
  const AboutIcon = ENTRY_ICONS.about;

  return (
    <aside className="seven-rail" data-tauri-drag-region>
      {compact ? (
        <button
          className="seven-rail__item seven-rail__find"
          type="button"
          aria-label={s.categories.search.placeholder}
          title={s.categories.search.placeholder}
          onClick={onOpenSearch}
        >
          <Search size={17} strokeWidth={1.8} aria-hidden="true" />
        </button>
      ) : (
        <label className="seven-search">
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
      <nav className="seven-rail__entries" aria-label={text.seven.entriesLabel}>
        {entries
          .filter((entry) => !entry.footer)
          .map((entry) => {
            const Icon = ENTRY_ICONS[entry.id];
            const label = text.seven.entries[entry.id];
            const isActive = entry.id === active;
            const showCount = !compact && entry.id === "modules" && modulesSummary.total > 0;
            return (
              <button
                key={entry.id}
                className={`seven-rail__item${isActive ? " seven-rail__item--active" : ""}`}
                type="button"
                data-entry={entry.id}
                aria-current={isActive ? "true" : undefined}
                aria-label={compact ? label : undefined}
                title={compact ? label : undefined}
                onClick={() => onEntry(entry)}
              >
                <Icon size={17} strokeWidth={1.8} aria-hidden="true" />
                {compact ? null : <span className="seven-rail__label">{label}</span>}
                {showCount ? <span className="seven-rail__badge">{text.seven.enabled(modulesSummary.on, modulesSummary.total)}</span> : null}
                {unreadEntries.has(entry.id) ? <i className="seven-rail__dot" aria-label={s.categories.whatsNew.badge} /> : null}
              </button>
            );
          })}
      </nav>
      <div className="seven-rail__foot">
        {changedCount > 0 ? (
          <button
            className="seven-rail__changed"
            type="button"
            data-seven-changed
            aria-label={text.changedCount(changedCount)}
            title={compact ? text.changedCount(changedCount) : undefined}
            onClick={onChanged}
          >
            <ListRestart size={14} strokeWidth={1.8} aria-hidden="true" />
            <span>{compact ? changedCount : text.changedCount(changedCount)}</span>
          </button>
        ) : null}
        {compact ? null : <div className="seven-rail__switch">{layoutSwitch}</div>}
        {aboutEntry ? (
          <button
            className={`seven-rail__about${aboutActive ? " seven-rail__about--active" : ""}`}
            type="button"
            data-entry={aboutEntry.id}
            aria-current={aboutActive ? "true" : undefined}
            aria-label={compact ? `${s.project.appName} · ${text.seven.entries.about}` : undefined}
            title={compact ? `${s.project.appName} · ${text.seven.entries.about}` : undefined}
            onClick={() => onEntry(aboutEntry)}
          >
            <AboutIcon size={17} strokeWidth={1.8} aria-hidden="true" />
            {compact ? null : (
              <span className="seven-rail__about-text">
                <strong>{s.project.appName}</strong>
                <small>{text.seven.entries.about}</small>
              </span>
            )}
            {unreadEntries.has(aboutEntry.id) ? <i className="seven-rail__dot" aria-label={s.categories.whatsNew.badge} /> : null}
          </button>
        ) : null}
      </div>
    </aside>
  );
}
