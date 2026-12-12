import { useEffect, useRef, useState } from "react";
import { useTranslation } from "../../i18n";
import { isMacOS, useUnsupportedFeatures } from "../../lib/platform";
import { useSlotEntries } from "../../features/plugin-kernel/useSlotEntries";
import { entryOf, entryTabs, isCategoryAvailable, pagesUnderTab, tabLeadOf, type SettingsCategory, type TabbedCategory, type TabLead } from "./categories";
import { categorySlot } from "./slots/categorySlot";
import { SettingsSubTabs } from "./SettingsSubTabs";
import "./SettingsTabs.css";

export function SettingsTabs({
  category,
  hidden,
  unreadPages,
  onCategoryChange,
}: {
  category: SettingsCategory;
  hidden?: ReadonlySet<SettingsCategory>;
  unreadPages?: ReadonlySet<SettingsCategory>;
  onCategoryChange: (category: SettingsCategory) => void;
}) {
  const text = useTranslation().settings.categories;
  const unsupported = useUnsupportedFeatures();
  useSlotEntries(categorySlot);
  const entry = entryOf(category);
  const bar = useRef<HTMLDivElement>(null);
  const [edges, setEdges] = useState({ start: false, end: false });
  const lead = tabLeadOf(category);
  const shown = (page: SettingsCategory) => isCategoryAvailable(page, unsupported, isMacOS) && (page === category || !hidden?.has(page));
  const under = (tab: SettingsCategory) => pagesUnderTab(tab).filter(shown);
  const tabs = entry ? entryTabs(entry).filter((tab) => tabLeadOf(tab) === tab && under(tab).length > 0) : [];
  const showBar = tabs.length > 1;

  useEffect(() => {
    const node = bar.current;
    if (!node) return;
    let frame = 0;
    const measure = () => {
      const box = node.getBoundingClientRect();
      const first = node.firstElementChild?.getBoundingClientRect();
      const last = node.lastElementChild?.getBoundingClientRect();
      const start = first ? first.left < box.left - 1 : false;
      const end = last ? last.right > box.right + 1 : false;
      setEdges((old) => (old.start === start && old.end === end ? old : { start, end }));
    };
    const onScroll = () => {
      if (frame !== 0) return;
      frame = window.requestAnimationFrame(() => {
        frame = 0;
        measure();
      });
    };
    measure();
    node.addEventListener("scroll", onScroll, { passive: true });
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    return () => {
      if (frame !== 0) window.cancelAnimationFrame(frame);
      node.removeEventListener("scroll", onScroll);
      observer.disconnect();
    };
  }, [entry, showBar]);

  useEffect(() => {
    bar.current?.querySelector<HTMLElement>(".settings-tabs__tab--active")?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [category]);

  const siblings = under(lead);
  const subTabs = siblings.length > 1 ? (
    <SettingsSubTabs
      tabs={siblings.map((page) => ({ id: page, label: page in text.tabs ? text.tabs[page as TabbedCategory] : text.parts[page as keyof typeof text.parts] ?? text[page] }))}
      active={category}
      label={text.sections[lead as TabLead]}
      unread={unreadPages}
      onChange={onCategoryChange}
    />
  ) : null;
  if (!entry || !showBar) return subTabs;
  const move = (from: TabbedCategory, step: number) => {
    const next = tabs[(tabs.indexOf(from) + step + tabs.length) % tabs.length];
    onCategoryChange(under(next)[0]);
    requestAnimationFrame(() => document.querySelector<HTMLButtonElement>(`.settings-tabs__tab[data-tab='${next}']`)?.focus());
  };
  return (
    <>
    <div ref={bar} className="settings-tabs" data-fade-start={edges.start || undefined} data-fade-end={edges.end || undefined} role="tablist" aria-label={text.entries[entry]} data-tauri-drag-region>
      {tabs.map((tab) => {
        const active = tab === lead;
        return (
          <button
            key={tab}
            className={`settings-tabs__tab${active ? " settings-tabs__tab--active" : ""}`}
            type="button"
            role="tab"
            aria-selected={active}
            tabIndex={active ? 0 : -1}
            data-tab={tab}
            onClick={() => { if (!active) onCategoryChange(under(tab)[0]); }}
            onKeyDown={(event) => {
              if (event.key === "ArrowRight") { event.preventDefault(); move(tab, 1); }
              else if (event.key === "ArrowLeft") { event.preventDefault(); move(tab, -1); }
              else if (event.key === "Home") { event.preventDefault(); move(tabs[tabs.length - 1], 1); }
              else if (event.key === "End") { event.preventDefault(); move(tabs[0], -1); }
            }}
          >
            {under(tab).length > 1 ? text.sections[tab as TabLead] : text.tabs[tab]}
            {unreadPages && under(tab).some((page) => unreadPages.has(page)) ? <span className="settings-tabs__new">{text.whatsNew.badge}</span> : null}
          </button>
        );
      })}
    </div>
    {subTabs}
    </>
  );
}
