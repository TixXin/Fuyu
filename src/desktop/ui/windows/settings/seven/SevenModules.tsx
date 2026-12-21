import { useId, useRef, type KeyboardEvent } from "react";
import { ArrowLeft } from "lucide-react";
import { SettingsSwitch } from "../../../components/settings/SettingsSwitch";
import type { SettingsLayoutFeatureSwitch } from "../../../features/plugin-kernel/settingsSlots";
import { useTranslation } from "../../../i18n";
import type { SettingsCategory } from "../categories";
import { CATEGORY_ICONS } from "../SettingsSidebar";
import { SettingsPageStack } from "../stack/SettingsPageStack";
import { sevenModuleLabel, type SevenModule, type SevenModuleGroup } from "./sevenNav";
import "./SevenModules.css";

const GROUPS: readonly SevenModuleGroup[] = ["builtin", "plugins"];

function moveFocus(event: KeyboardEvent<HTMLElement>) {
  if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
  const items = [...event.currentTarget.querySelectorAll<HTMLElement>("[data-module]")];
  const at = items.findIndex((item) => item === document.activeElement);
  if (at < 0) return;
  event.preventDefault();
  items[(at + (event.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
}

export function SevenModules({
  modules,
  activeModule,
  activePage,
  narrow,
  step,
  switches,
  usable,
  off,
  unread,
  onSelectModule,
  onSelectPage,
  onBack,
}: {
  modules: readonly SevenModule[];
  activeModule: SevenModule;
  activePage: SettingsCategory;
  narrow: boolean;
  step: "list" | "detail";
  switches: readonly SettingsLayoutFeatureSwitch[];
  usable: (page: SettingsCategory) => boolean;
  off: (page: SettingsCategory) => boolean;
  unread: ReadonlySet<string>;
  onSelectModule: (mod: SevenModule) => void;
  onSelectPage: (page: SettingsCategory) => void;
  onBack: () => void;
}) {
  const s = useTranslation().settings;
  const text = s.layoutNav;
  const id = useId();
  const scroller = useRef<HTMLDivElement>(null);
  const switchOf = (feature: string | undefined) => (feature ? switches.find((item) => item.id === feature && item.available) : undefined);
  const showList = !narrow || step === "list";
  const showDetail = !narrow || step === "detail";
  const activeLabel = sevenModuleLabel(activeModule, text);
  const activeSwitch = switchOf(activeModule.feature);

  return (
    <div className="seven-modules" data-step={step}>
      {showList ? (
        <nav className="seven-modules__list" aria-label={text.seven.modulesLabel} onKeyDown={moveFocus}>
          {GROUPS.map((group) => {
            const list = modules.filter((mod) => mod.group === group && mod.pages.some(usable));
            if (list.length === 0) return null;
            return (
              <div key={group} className="seven-modules__group">
                <p className="seven-modules__heading">{text.seven.moduleGroups[group]}</p>
                {list.map((mod) => {
                  const Icon = CATEGORY_ICONS[mod.pages[0]];
                  const label = sevenModuleLabel(mod, text);
                  const toggle = switchOf(mod.feature);
                  const dim = mod.pages.filter(usable).every(off);
                  const active = mod.id === activeModule.id;
                  return (
                    <div
                      key={mod.id}
                      className={`seven-modules__row${active ? " seven-modules__row--active" : ""}${dim ? " seven-modules__row--dim" : ""}`}
                    >
                      <button
                        className="seven-modules__item"
                        type="button"
                        data-module={mod.id}
                        aria-current={active ? "page" : undefined}
                        onClick={() => onSelectModule(mod)}
                      >
                        <Icon size={16} strokeWidth={1.8} aria-hidden="true" />
                        <span>{label}</span>
                        {mod.pages.some((page) => unread.has(page)) ? <i className="settings-tabs__new">{s.categories.whatsNew.badge}</i> : null}
                      </button>
                      {toggle ? (
                        <SettingsSwitch
                          id={`${id}-${mod.id}`}
                          checked={toggle.enabled}
                          ariaLabel={text.toggle(label)}
                          onChange={(next) => toggle.toggle(next)}
                        />
                      ) : null}
                    </div>
                  );
                })}
              </div>
            );
          })}
        </nav>
      ) : null}
      {showDetail ? (
        <div className="seven-modules__detail" data-page={activePage}>
          {narrow ? (
            <div className="seven-modules__detail-head">
              <button
                className="seven-back"
                type="button"
                aria-label={text.backToList}
                title={text.backToList}
                onClick={onBack}
              >
                <ArrowLeft size={17} strokeWidth={1.9} aria-hidden="true" />
              </button>
              <h2 className="seven-modules__detail-title">{activeLabel}</h2>
              {activeSwitch ? (
                <SettingsSwitch
                  id={`${id}-detail-${activeModule.id}`}
                  checked={activeSwitch.enabled}
                  ariaLabel={text.toggle(activeLabel)}
                  onChange={(next) => activeSwitch.toggle(next)}
                />
              ) : null}
            </div>
          ) : null}
          <div className="seven-modules__detail-scroll" ref={scroller}>
            <SettingsPageStack pages={activeModule.pages} active={activePage} scroller={scroller} onSelect={onSelectPage} />
          </div>
        </div>
      ) : null}
    </div>
  );
}
