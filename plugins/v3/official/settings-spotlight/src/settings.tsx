import type { Context, SettingsLayoutProps } from "@fuyu/plugin-base";
import { useId, useMemo, useState, useSyncExternalStore } from "react";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import { featureStats, groupCategories, nextCursor, resolveActiveEntry, siblingsForEntry, tabsForEntry } from "./model.ts";
import { textFor } from "./text.ts";
import "./styles.css";

const MAX_HITS = 8;

function SearchIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <circle cx="11" cy="11" r="8" />
      <path d="m21 21-4.3-4.3" />
    </svg>
  );
}

function GridIcon() {
  return (
    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="3" y="3" width="7" height="7" rx="1.5" />
      <rect x="14" y="3" width="7" height="7" rx="1.5" />
      <rect x="3" y="14" width="7" height="7" rx="1.5" />
      <rect x="14" y="14" width="7" height="7" rx="1.5" />
    </svg>
  );
}

function SpotlightSettingsLayout(props: SettingsLayoutProps) {
  const locale = useSyncExternalStore(onLocaleChange, currentLocale, currentLocale);
  const text = textFor(locale);
  const listId = useId();
  const [query, setQuery] = useState("");
  const [cursor, setCursor] = useState(0);
  const [showGrid, setShowGrid] = useState(props.activeCategory === "overview");

  const searching = query.trim() !== "";
  const hits = useMemo(() => (searching ? props.search(query).slice(0, MAX_HITS) : []), [props, query, searching]);
  const activeCursor = Math.min(cursor, Math.max(hits.length - 1, 0));

  const sections = useMemo(() => groupCategories(props.categories), [props.categories]);
  const activeEntry = useMemo(() => resolveActiveEntry(props.activeCategory, props.categories), [props.activeCategory, props.categories]);
  const subTabs = useMemo(() => tabsForEntry(activeEntry, props.categories), [activeEntry, props.categories]);
  const siblings = useMemo(() => siblingsForEntry(activeEntry, props.categories), [activeEntry, props.categories]);
  const stats = useMemo(() => featureStats(props.featureSwitches), [props.featureSwitches]);

  const inGrid = showGrid || props.activeCategory === "overview";
  const pageWidth = inGrid ? "wide" : props.pageWidth;

  const openCategory = (id: string) => {
    setShowGrid(false);
    props.onSelectCategory(id);
  };

  const openHit = (index: number) => {
    const hit = hits[index];
    if (!hit) return;
    setShowGrid(false);
    setQuery("");
    props.onFocusRow(hit.page, hit.title);
  };

  const rootClass = `fuyu-sp ${props.env.isMacOS ? "fuyu-sp--mac" : "fuyu-sp--win"}`;

  return (
    <div className={rootClass} data-page-width={pageWidth}>
      {props.windowControls}
      {props.devBar}

      <header className="fuyu-sp__bar" data-tauri-drag-region>
        <div className="fuyu-sp__left" data-tauri-drag-region>
          <button
            type="button"
            className={inGrid ? "fuyu-sp__home fuyu-sp__home--active" : "fuyu-sp__home"}
            aria-label={text.backToGrid}
            onClick={() => {
              setShowGrid(true);
              props.onSelectCategory("overview");
            }}
          >
            <GridIcon />
            <span>{text.allSettings}</span>
          </button>
          {!inGrid && (
            <>
              <span className="fuyu-sp__crumb-sep" aria-hidden="true">/</span>
              <span className="fuyu-sp__crumb-current">{props.pageTitle}</span>
            </>
          )}
        </div>

        <div className="fuyu-sp__search-wrap">
          <div className="fuyu-sp__search">
            <SearchIcon />
            <input
              type="text"
              value={query}
              placeholder={text.searchPlaceholder}
              aria-label={text.searchPlaceholder}
              role="combobox"
              aria-expanded={searching}
              aria-controls={listId}
              aria-activedescendant={searching && hits.length > 0 ? `${listId}-${activeCursor}` : undefined}
              onChange={(event) => {
                setQuery(event.currentTarget.value);
                setCursor(0);
              }}
              onKeyDown={(event) => {
                if (event.key === "Escape" && searching) {
                  event.preventDefault();
                  event.stopPropagation();
                  setQuery("");
                } else if (event.key === "ArrowDown") {
                  event.preventDefault();
                  setCursor(nextCursor(activeCursor, 1, hits.length));
                } else if (event.key === "ArrowUp") {
                  event.preventDefault();
                  setCursor(nextCursor(activeCursor, -1, hits.length));
                } else if (event.key === "Enter" && hits.length > 0) {
                  event.preventDefault();
                  openHit(activeCursor);
                }
              }}
            />
            {searching && (
              <button type="button" className="fuyu-sp__clear" aria-label={text.clearSearch} onClick={() => setQuery("")}>
                ×
              </button>
            )}
          </div>
          {searching && (
            <div className="fuyu-sp__hits" id={listId} role="listbox" aria-label={text.searchPlaceholder}>
              {hits.length === 0 ? (
                <p className="fuyu-sp__empty">{text.noResults}</p>
              ) : (
                hits.map((hit, index) => (
                  <button
                    key={`${hit.page}:${hit.group ?? ""}:${hit.title}`}
                    id={`${listId}-${index}`}
                    type="button"
                    role="option"
                    aria-selected={index === activeCursor}
                    className={index === activeCursor ? "fuyu-sp__hit fuyu-sp__hit--active" : "fuyu-sp__hit"}
                    onPointerMove={() => setCursor(index)}
                    onClick={() => openHit(index)}
                  >
                    <strong>{hit.title}</strong>
                    <small>{hit.pageLabel}{hit.group ? ` · ${hit.group}` : ""}</small>
                  </button>
                ))
              )}
            </div>
          )}
        </div>

        <div className="fuyu-sp__right" data-tauri-drag-region>
          {!inGrid && props.titleAction}
          {props.layoutSwitch}
        </div>
      </header>

      {!inGrid && siblings.length > 1 && (
        <nav className="fuyu-sp__ribbon" aria-label={text.allSettings}>
          {siblings.map((item) => {
            const Icon = item.icon;
            const active = activeEntry?.id === item.id;
            return (
              <button
                key={item.id}
                type="button"
                className={active ? "fuyu-sp__pill fuyu-sp__pill--active" : "fuyu-sp__pill"}
                onClick={() => openCategory(item.id)}
              >
                <Icon size={13} strokeWidth={1.9} />
                <span>{item.entryLabel ?? item.label}</span>
                {item.unread && <span className="fuyu-sp__new">{text.unreadBadge}</span>}
              </button>
            );
          })}
        </nav>
      )}

      {!inGrid && subTabs.length > 1 && (
        <div className="fuyu-sp__subtabs" role="tablist">
          {subTabs.map((tab) => {
            const active = props.activeCategory === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                role="tab"
                aria-selected={active}
                className={active ? "fuyu-sp__subtab fuyu-sp__subtab--active" : "fuyu-sp__subtab"}
                onClick={() => openCategory(tab.id)}
              >
                <span>{tab.label}</span>
                {tab.unread && <span className="fuyu-sp__new">{text.unreadBadge}</span>}
              </button>
            );
          })}
        </div>
      )}

      <div className="fuyu-sp__scroll">
        {inGrid ? (
          <div className="fuyu-sp__grid-shell">
            {stats.total > 0 && (
              <section className="fuyu-sp__strip">
                <div className="fuyu-sp__strip-head">
                  <h2>{text.featuresTitle}</h2>
                  <div className="fuyu-sp__strip-meta">
                    <span>{text.featuresOn(stats.on, stats.total)}</span>
                    {props.whatsNew.unreadPages.size > 0 && (
                      <button type="button" className="fuyu-sp__mark-read" onClick={props.whatsNew.markAllRead}>
                        {text.markAllRead}
                      </button>
                    )}
                  </div>
                </div>
                <div className="fuyu-sp__toggles">
                  {props.featureSwitches
                    .filter((item) => item.available)
                    .map((item) => (
                      <button
                        key={item.id}
                        type="button"
                        aria-pressed={item.enabled}
                        className={item.enabled ? "fuyu-sp__toggle fuyu-sp__toggle--on" : "fuyu-sp__toggle"}
                        onClick={() => item.toggle()}
                      >
                        <span className="fuyu-sp__dot" aria-hidden="true" />
                        <span>{item.label}</span>
                      </button>
                    ))}
                </div>
              </section>
            )}

            {sections.map((section) => (
              <section key={section.key} className="fuyu-sp__section">
                <div className="fuyu-sp__section-head">
                  <h3>{text.groups[section.key]}</h3>
                  <span>{text.pagesCount(section.items.length)}</span>
                </div>
                <div className="fuyu-sp__cards">
                  {section.items.map((item) => {
                    const Icon = item.icon;
                    return (
                      <button key={item.id} type="button" className="fuyu-sp__card" onClick={() => openCategory(item.id)}>
                        <span className="fuyu-sp__card-icon" aria-hidden="true">
                          <Icon size={16} strokeWidth={1.9} />
                        </span>
                        <span className="fuyu-sp__card-label">
                          <strong>{item.entryLabel ?? item.label}</strong>
                        </span>
                        {item.unread && <span className="fuyu-sp__new">{text.unreadBadge}</span>}
                      </button>
                    );
                  })}
                </div>
              </section>
            ))}
          </div>
        ) : (
          <div className="fuyu-sp__detail-body">
            <div className="fuyu-sp__detail-head">
              <h1>{props.pageTitle}</h1>
            </div>
            {props.children}
          </div>
        )}
      </div>
    </div>
  );
}

export default function apply(ctx: Context) {
  bindLocale(ctx);
  ctx.slots.add("settings.layout/v1", {
    id: "spotlight",
    title: { "zh-CN": "聚焦顶栏", en: "Spotlight bar" },
    description: {
      "zh-CN": "顶部居中搜索 + 卡片网格总览，按分组快速直达设置",
      en: "Centered search bar and category card grid for fast navigation",
    },
    defaultSize: { width: 1060, height: 740 },
    initialCategory: "overview",
    component: SpotlightSettingsLayout,
  });
}
