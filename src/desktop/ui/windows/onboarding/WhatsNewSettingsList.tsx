import { useMemo } from "react";
import { Settings } from "lucide-react";
import { settingsCategoryIcon, type SettingsCategory } from "../../features/plugin-kernel/settingsCategories";
import { useTranslation } from "../../i18n";
import type { GuideNewSetting } from "./useReleaseGuideData";
import "./WhatsNewSettingsList.css";

export function WhatsNewSettingsList({ items, onOpenSettings }: { items: readonly GuideNewSetting[]; onOpenSettings?: () => void }) {
  const t = useTranslation();
  const text = t.onboarding.whatsNew;
  const pages = useMemo(() => {
    const grouped = new Map<SettingsCategory, GuideNewSetting[]>();
    for (const item of items) grouped.set(item.page, [...(grouped.get(item.page) ?? []), item]);
    return [...grouped.entries()];
  }, [items]);

  return (
    <div className="whats-new-settings" aria-label={text.settingsListLabel}>
      <div className="whats-new-settings__pages">
        {pages.map(([page, entries]) => {
          const Icon = settingsCategoryIcon(page);
          return (
            <section key={page} className="whats-new-settings__page" data-whats-new-page={page}>
              <h3 className="whats-new-settings__page-title">
                <span className="whats-new-settings__page-icon" aria-hidden="true">
                  <Icon size={13} />
                </span>
                <span>{t.settings.categories[page]}</span>
                <span className="whats-new-settings__count">{entries.length}</span>
              </h3>
              <ul className="whats-new-settings__items">
                {entries.map((entry) => (
                  <li key={`${entry.group}:${entry.title}`} className="whats-new-settings__item">
                    {entry.group && <span className="whats-new-settings__group">{entry.group}</span>}
                    <span className="whats-new-settings__title">{entry.title}</span>
                  </li>
                ))}
              </ul>
            </section>
          );
        })}
      </div>
      {onOpenSettings && (
        <button className="onboarding-release__link" type="button" data-action="whats-new-open-settings" onClick={onOpenSettings}>
          <Settings size={14} aria-hidden="true" />
          {text.openSettings}
        </button>
      )}
    </div>
  );
}
