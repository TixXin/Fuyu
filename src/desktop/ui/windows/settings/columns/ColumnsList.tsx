import { useId, type KeyboardEvent } from "react";
import { Cable, Database, FolderSync, History, LifeBuoy, ListRestart, Network, Power, type LucideIcon } from "lucide-react";
import { SettingsSwitch } from "../../../components/settings/SettingsSwitch";
import type { SettingsLayoutFeatureSwitch } from "../../../features/plugin-kernel/settingsSlots";
import { useTranslation } from "../../../i18n";
import type { SettingsCategory } from "../categories";
import { CATEGORY_ICONS } from "../SettingsSidebar";
import type { ColumnsArea, ColumnsLeaf, ColumnsLeafId } from "./columnsNav";

const LEAF_ICONS: Partial<Record<ColumnsLeafId, LucideIcon>> = {
  startup: Power,
  data: Database,
  sync: FolderSync,
  network: Network,
  api: Cable,
  changed: ListRestart,
  changelog: History,
  help: LifeBuoy,
};

export interface ColumnsExtraPage {
  readonly id: SettingsCategory;
  readonly label: string;
}

function moveFocus(event: KeyboardEvent<HTMLElement>) {
  if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
  const items = [...event.currentTarget.querySelectorAll<HTMLElement>("[data-leaf]")];
  const at = items.findIndex((item) => item === document.activeElement);
  if (at < 0) return;
  event.preventDefault();
  items[(at + (event.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
}

export function ColumnsList({ area, activeLeaf, activePage, extras, switches, usable, off, unread, onLeaf, onExtra }: {
  area: ColumnsArea;
  activeLeaf: string | null;
  activePage: SettingsCategory;
  extras: readonly ColumnsExtraPage[];
  switches: readonly SettingsLayoutFeatureSwitch[];
  usable: (page: SettingsCategory) => boolean;
  off: (page: SettingsCategory) => boolean;
  unread: ReadonlySet<string>;
  onLeaf: (leaf: ColumnsLeaf) => void;
  onExtra: (page: SettingsCategory) => void;
}) {
  const s = useTranslation().settings;
  const text = s.layoutNav;
  const id = useId();
  const areaName = text.columns.areas[area.id];
  const switchOf = (feature: string | undefined) => (feature ? switches.find((item) => item.id === feature && item.available) : undefined);
  const master = switchOf(area.master);
  return (
    <nav className="cols-list" aria-label={text.columns.pagesOf(areaName)} onKeyDown={moveFocus}>
      {master ? (
        <div className="cols-list__master">
          <label htmlFor={`${id}-master`}>{master.label}</label>
          <SettingsSwitch id={`${id}-master`} checked={master.enabled} onChange={(next) => master.toggle(next)} />
        </div>
      ) : null}
      <div className="cols-list__scroll">
        {area.sections.map((section, index) => {
          const leaves = section.leaves.filter((leaf) => leaf.pages.some(usable));
          if (leaves.length === 0) return null;
          return (
            <div key={section.id ?? `plain-${index}`} className="cols-list__section">
              {section.id ? <p className="cols-list__heading">{text.columns.sections[section.id]}</p> : null}
              {leaves.map((leaf) => {
                const Icon = LEAF_ICONS[leaf.id] ?? CATEGORY_ICONS[leaf.pages[0]];
                const label = text.columns.leaves[leaf.id];
                const toggle = switchOf(leaf.feature);
                const dim = leaf.pages.filter(usable).every(off);
                const active = leaf.id === activeLeaf;
                return (
                  <div key={leaf.id} className={`cols-list__row${active ? " cols-list__row--active" : ""}${dim ? " cols-list__row--dim" : ""}`}>
                    <button className="cols-list__leaf" type="button" data-leaf={leaf.id} aria-current={active ? "page" : undefined} onClick={() => onLeaf(leaf)}>
                      <Icon size={16} strokeWidth={1.8} aria-hidden="true" />
                      <span>{label}</span>
                      {leaf.pages.some((page) => unread.has(page)) ? <i className="settings-tabs__new">{s.categories.whatsNew.badge}</i> : null}
                    </button>
                    {toggle ? <SettingsSwitch id={`${id}-${leaf.id}`} checked={toggle.enabled} ariaLabel={text.toggle(label)} onChange={(next) => toggle.toggle(next)} /> : null}
                  </div>
                );
              })}
            </div>
          );
        })}
        {extras.length > 0 ? (
          <div className="cols-list__section">
            <p className="cols-list__heading">{text.other}</p>
            {extras.map((extra) => (
              <div key={extra.id} className={`cols-list__row${extra.id === activePage ? " cols-list__row--active" : ""}`}>
                <button className="cols-list__leaf" type="button" data-leaf={extra.id} aria-current={extra.id === activePage ? "page" : undefined} onClick={() => onExtra(extra.id)}>
                  <span>{extra.label}</span>
                </button>
              </div>
            ))}
          </div>
        ) : null}
      </div>
    </nav>
  );
}
