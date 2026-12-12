import { useRef, useState, type ReactNode } from "react";
import { ChevronLeft } from "lucide-react";
import { useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform";
import { entryOf, parentOf, tabLeadOf, type SettingsCategory, type TabLead } from "./categories";
import { DevBar } from "./DevBar";
import { pageWidthOf } from "./pageWidth";
import { SettingsTabs } from "./SettingsTabs";
import { SettingsSidebar } from "./SettingsSidebar";
import { useFoundRow, type FoundRow } from "./useFoundRow";
import { useSettingsPageSwitch, type SettingsSwitchMotion } from "./useSettingsPageSwitch";
import type { SettingsWhatsNewView } from "./useSettingsWhatsNew";
import { WindowControls } from "./WindowControls";
import "./LayoutEditor.css";
import "./SettingsSidebarNarrow.css";
import "./SettingsMac.css";

export function LayoutEditor({
  category,
  hidden,
  whatsNew,
  titleAction,
  entering,
  motion,
  children,
  onCategoryChange,
}: {
  category: SettingsCategory;
  hidden?: ReadonlySet<SettingsCategory>;
  whatsNew?: SettingsWhatsNewView;
  titleAction?: ReactNode;
  entering?: boolean;
  motion: SettingsSwitchMotion;
  children: ReactNode;
  onCategoryChange: (category: SettingsCategory) => void;
}) {
  const t = useTranslation();
  const panel = useRef<HTMLDivElement>(null);
  const layout = useRef<HTMLDivElement>(null);
  const skipSwitch = useSettingsPageSwitch(category, layout, panel, motion);
  const [found, setFound] = useState<FoundRow | null>(null);
  useFoundRow(found, category, panel);
  const parent = parentOf(category);
  const pageTitle = (page: SettingsCategory) => {
    const owner = entryOf(page);
    return owner ? t.settings.categories.entries[owner] : t.settings.categories[page];
  };
  const lead = tabLeadOf(category);
  const subPageTitle = lead in t.settings.categories.sections ? t.settings.categories.sections[lead as TabLead] : t.settings.categories[category];
  return (
    <div className={`settings-layout${entering ? " settings-layout--enter" : ""}`} ref={layout} data-tauri-drag-region>
      {!isMacOS && <WindowControls style="windows" />}
      <DevBar onReplayWhatsNew={whatsNew?.onReplay} />
      <div className="settings-sidebar-card" data-tauri-drag-region>
        <SettingsSidebar
          category={category}
          hidden={hidden}
          whatsNew={whatsNew}
          onCategoryChange={onCategoryChange}
          onRowOpen={(page, title) => {
            skipSwitch();
            onCategoryChange(page);
            setFound({ page, title, at: Date.now() });
          }}
        />
      </div>

      <div className="settings-content" data-page={category} data-page-width={pageWidthOf(category)}>
        <div className="settings-page__header" data-tauri-drag-region>
          {parent ? (
            <div className="settings-page__crumb" data-tauri-drag-region>
              <button className="settings-page__crumb-back" type="button" title={t.settings.categories.backTo(pageTitle(parent))} onClick={() => onCategoryChange(parent)}>
                <ChevronLeft size={18} strokeWidth={2} aria-hidden="true" />
                <span>{pageTitle(parent)}</span>
              </button>
              <span className="settings-page__crumb-sep" aria-hidden="true">/</span>
              <h1 className="settings-page__title" data-tauri-drag-region>{subPageTitle}</h1>
            </div>
          ) : (
            <h1 className="settings-page__title" data-tauri-drag-region>{pageTitle(category)}</h1>
          )}
          {titleAction ? <div className="settings-page__actions">{titleAction}</div> : null}
        </div>
        <SettingsTabs category={category} hidden={hidden} unreadPages={whatsNew?.unreadPages} onCategoryChange={onCategoryChange} />
        <div className="editor-panel" key={category} ref={panel}>
          {children}
        </div>
      </div>
    </div>
  );
}
