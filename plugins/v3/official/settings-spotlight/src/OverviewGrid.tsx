import type { SettingsLayoutCategory, SettingsLayoutFeatureSwitch } from "@fuyu/plugin-base";
import { useMemo, useState } from "react";
import { featureStats, tabsForEntry, type CategorySection, type SectionKey } from "./model.ts";
import type { SpotlightText } from "./text.ts";

function ArrowRightIcon() {
  return (
    <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="m9 18 6-6-6-6" />
    </svg>
  );
}

export function OverviewGrid({
  categories,
  mainSections,
  footerCategories,
  featureSwitches,
  unreadCount,
  text,
  groupName,
  onMarkAllRead,
  onOpenCategory,
}: {
  categories: readonly SettingsLayoutCategory[];
  mainSections: readonly CategorySection[];
  footerCategories: readonly SettingsLayoutCategory[];
  featureSwitches: readonly SettingsLayoutFeatureSwitch[];
  unreadCount: number;
  text: SpotlightText;
  groupName: (key: SectionKey) => string;
  onMarkAllRead: () => void;
  onOpenCategory: (id: string) => void;
}) {
  const [collapsed, setCollapsed] = useState(false);
  const stats = useMemo(() => featureStats(featureSwitches), [featureSwitches]);
  const availableIds = useMemo(
    () => new Set(categories.filter((item) => item.available).map((item) => item.id)),
    [categories],
  );

  return (
    <div className="fuyu-sp__grid-shell">
      {stats.total > 0 && (
        <section className="fuyu-sp__strip">
          <div className="fuyu-sp__strip-head">
            <div className="fuyu-sp__strip-title">
              <h2>{text.featuresTitle}</h2>
              <span className="fuyu-sp__strip-count">{text.featuresOn(stats.on, stats.total)}</span>
            </div>
            <div className="fuyu-sp__strip-meta">
              {unreadCount > 0 && (
                <button type="button" className="fuyu-sp__mark-read" onClick={onMarkAllRead}>
                  {text.markAllRead}
                </button>
              )}
              <button
                type="button"
                className="fuyu-sp__collapse-btn"
                aria-expanded={!collapsed}
                onClick={() => setCollapsed((prev) => !prev)}
              >
                {collapsed ? text.expandFeatures : text.collapseFeatures}
              </button>
            </div>
          </div>
          {!collapsed && (
            <div className="fuyu-sp__toggles">
              {featureSwitches
                .filter((item) => item.available)
                .map((item) => {
                  const canJump = item.enabled && item.categoryId && availableIds.has(item.categoryId);
                  return (
                    <span
                      key={item.id}
                      className={item.enabled ? "fuyu-sp__toggle-chip fuyu-sp__toggle-chip--on" : "fuyu-sp__toggle-chip"}
                    >
                      <button
                        type="button"
                        aria-pressed={item.enabled}
                        className="fuyu-sp__toggle"
                        onClick={() => item.toggle()}
                      >
                        <span className="fuyu-sp__dot" aria-hidden="true" />
                        <span>{item.label}</span>
                      </button>
                      {canJump && (
                        <button
                          type="button"
                          className="fuyu-sp__toggle-go"
                          aria-label={text.openFeature(item.label)}
                          title={text.openFeature(item.label)}
                          onClick={() => onOpenCategory(item.categoryId)}
                        >
                          <ArrowRightIcon />
                        </button>
                      )}
                    </span>
                  );
                })}
            </div>
          )}
        </section>
      )}

      {mainSections.map((section) => (
        <section key={section.key} className="fuyu-sp__section">
          <div className="fuyu-sp__section-head">
            <h3>{groupName(section.key)}</h3>
            <span>{text.pagesCount(section.items.length)}</span>
          </div>
          <div className="fuyu-sp__cards">
            {section.items.map((item) => {
              const Icon = item.icon;
              const tabCount = tabsForEntry(item, categories).length;
              return (
                <button key={item.id} type="button" className="fuyu-sp__card" onClick={() => onOpenCategory(item.id)}>
                  <span className="fuyu-sp__card-icon" aria-hidden="true">
                    <Icon size={16} strokeWidth={1.9} />
                  </span>
                  <span className="fuyu-sp__card-label">
                    <strong>{item.entryLabel ?? item.label}</strong>
                    {tabCount > 1 && <small>{text.tabsCount(tabCount)}</small>}
                  </span>
                  {item.unread && <span className="fuyu-sp__new">{text.unreadBadge}</span>}
                </button>
              );
            })}
          </div>
        </section>
      ))}

      {footerCategories.length > 0 && (
        <footer className="fuyu-sp__footer">
          {footerCategories.map((item) => {
            const Icon = item.icon;
            return (
              <button key={item.id} type="button" className="fuyu-sp__footer-btn" onClick={() => onOpenCategory(item.id)}>
                <Icon size={13} strokeWidth={1.9} />
                <span>{item.entryLabel ?? item.label}</span>
                {item.unread && <span className="fuyu-sp__new">{text.unreadBadge}</span>}
              </button>
            );
          })}
        </footer>
      )}
    </div>
  );
}
