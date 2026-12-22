import type { Context, SettingsLayoutProps } from "@fuyu/plugin-base";
import { useEffect, useMemo, useRef, useSyncExternalStore } from "react";
import { bindLocale, currentLocale, onLocaleChange, type Locale } from "./locale.ts";
import {
  groupLabelFor,
  parentEntryFor,
  resolveActiveEntry,
  siblingsForEntry,
  splitSections,
  tabsForEntry,
  type SectionKey,
} from "./model.ts";
import { OverviewGrid } from "./OverviewGrid.tsx";
import { SearchCommand } from "./SearchCommand.tsx";
import { textFor } from "./text.ts";
import "./bar.css";
import "./overview.css";

function resolveLocale(hostLocale: string | undefined, fallback: Locale): Locale {
  if (!hostLocale) return fallback;
  return hostLocale.toLowerCase().startsWith("zh") ? "zh-CN" : "en";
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

function ArrowLeftIcon() {
  return (
    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="m15 18-6-6 6-6" />
    </svg>
  );
}

function SpotlightSettingsLayout(props: SettingsLayoutProps) {
  const ctxLocale = useSyncExternalStore(onLocaleChange, currentLocale, currentLocale);
  const locale = resolveLocale(props.env.locale, ctxLocale);
  const text = textFor(locale);
  const scrollRef = useRef<HTMLDivElement>(null);
  const skipScrollResetRef = useRef(false);

  const { main: mainSections, footer: footerCategories } = useMemo(() => splitSections(props.categories), [props.categories]);
  const activeEntry = useMemo(() => resolveActiveEntry(props.activeCategory, props.categories), [props.activeCategory, props.categories]);
  const parentEntry = useMemo(() => parentEntryFor(props.activeCategory, props.categories), [props.activeCategory, props.categories]);
  const subTabs = useMemo(() => tabsForEntry(activeEntry, props.categories), [activeEntry, props.categories]);
  const siblings = useMemo(() => siblingsForEntry(activeEntry, props.categories), [activeEntry, props.categories]);

  const inGrid = props.activeCategory === "overview";
  const pageWidth = inGrid ? "wide" : props.pageWidth;
  const activeGroupKey: SectionKey | null = activeEntry ? (activeEntry.group ?? "other") : null;
  const groupName = (key: SectionKey) => groupLabelFor(key, props.groupLabels, text.groups);

  useEffect(() => {
    if (skipScrollResetRef.current) {
      skipScrollResetRef.current = false;
      return;
    }
    if (scrollRef.current) scrollRef.current.scrollTop = 0;
  }, [props.activeCategory]);

  const handleFocusRow = (page: string, title: string) => {
    skipScrollResetRef.current = page !== props.activeCategory;
    props.onFocusRow(page, title);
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
            onClick={() => props.onSelectCategory("overview")}
          >
            <GridIcon />
            <span>{text.allSettings}</span>
          </button>
          {!inGrid && activeGroupKey && activeGroupKey !== "other" && (
            <>
              <span className="fuyu-sp__crumb-sep" aria-hidden="true">/</span>
              <span className="fuyu-sp__crumb-group">{groupName(activeGroupKey)}</span>
            </>
          )}
          {!inGrid && (
            <>
              <span className="fuyu-sp__crumb-sep" aria-hidden="true">/</span>
              <span className="fuyu-sp__crumb-current">{props.pageTitle}</span>
            </>
          )}
        </div>

        <SearchCommand
          categories={props.categories}
          isMacOS={props.env.isMacOS}
          text={text}
          groupName={groupName}
          search={props.search}
          onSelectCategory={props.onSelectCategory}
          onFocusRow={handleFocusRow}
        />

        <div className="fuyu-sp__right" data-tauri-drag-region>
          {props.layoutSwitch}
        </div>
      </header>

      {!inGrid && (mainSections.length > 0 || siblings.length > 1) && (
        <nav className="fuyu-sp__ribbon" aria-label={text.switchGroup}>
          <div className="fuyu-sp__groups">
            {mainSections.map((section) => {
              const active = activeGroupKey === section.key;
              const unread = section.items.some((item) => item.unread);
              return (
                <button
                  key={section.key}
                  type="button"
                  className={active ? "fuyu-sp__group-pill fuyu-sp__group-pill--active" : "fuyu-sp__group-pill"}
                  onClick={() => {
                    const first = section.items[0];
                    if (first) props.onSelectCategory(first.id);
                  }}
                >
                  <span>{groupName(section.key)}</span>
                  {unread && <span className="fuyu-sp__unread-dot" aria-hidden="true" />}
                </button>
              );
            })}
          </div>
          {siblings.length > 1 && (
            <>
              <span className="fuyu-sp__ribbon-sep" aria-hidden="true" />
              <div className="fuyu-sp__siblings">
                {siblings.map((item) => {
                  const Icon = item.icon;
                  const active = activeEntry?.id === item.id;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      className={active ? "fuyu-sp__pill fuyu-sp__pill--active" : "fuyu-sp__pill"}
                      onClick={() => props.onSelectCategory(item.id)}
                    >
                      <Icon size={13} strokeWidth={1.9} />
                      <span>{item.entryLabel ?? item.label}</span>
                      {item.unread && <span className="fuyu-sp__new">{text.unreadBadge}</span>}
                    </button>
                  );
                })}
              </div>
            </>
          )}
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
                onClick={() => props.onSelectCategory(tab.id)}
              >
                <span>{tab.label}</span>
                {tab.unread && <span className="fuyu-sp__new">{text.unreadBadge}</span>}
              </button>
            );
          })}
        </div>
      )}

      <div className="fuyu-sp__scroll" ref={scrollRef}>
        {inGrid ? (
          <OverviewGrid
            categories={props.categories}
            mainSections={mainSections}
            footerCategories={footerCategories}
            featureSwitches={props.featureSwitches}
            unreadCount={props.whatsNew.unreadPages.size}
            text={text}
            groupName={groupName}
            onMarkAllRead={props.whatsNew.markAllRead}
            onOpenCategory={props.onSelectCategory}
          />
        ) : (
          <div className="fuyu-sp__detail-body">
            {parentEntry && parentEntry.id !== props.activeCategory && (
              <button type="button" className="fuyu-sp__back" onClick={() => props.onSelectCategory(parentEntry.id)}>
                <ArrowLeftIcon />
                <span>{text.backToParent(parentEntry.entryLabel ?? parentEntry.label)}</span>
              </button>
            )}
            <div className="fuyu-sp__detail-head">
              <h1>{props.pageTitle}</h1>
              {props.titleAction && <div className="fuyu-sp__detail-action">{props.titleAction}</div>}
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
