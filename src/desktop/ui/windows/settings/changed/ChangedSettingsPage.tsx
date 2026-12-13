import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsInlineConfirm } from "../../../components/settings/SettingsInlineConfirm";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { useTranslation } from "../../../i18n";
import { pagePath } from "../pagePath";
import type { SettingsPageProps } from "../slots/categorySlot";
import { useChangedSettingsValue } from "./changedContext";
import { defaultText, withDefaults } from "./field";
import { SettingLine } from "./SettingLine";
import "./ChangedSettingsPage.css";

export function ChangedSettingsPage({ settings, onSettingsChange, onOpenRow }: Pick<SettingsPageProps, "settings" | "onSettingsChange" | "onOpenRow">) {
  const s = useTranslation().settings;
  const text = s.changed;
  const { fields } = useChangedSettingsValue();
  const pages = [...new Set(fields.map((item) => item.page))];
  if (fields.length === 0) {
    return (
      <div className="changed-settings changed-settings--none" data-search="off">
        <strong>{text.none}</strong>
        <p>{text.noneHint}</p>
      </div>
    );
  }
  return (
    <div className="changed-settings" data-search="off">
      <div className="changed-settings__top">
        <span role="status">{text.intro(fields.length)}</span>
        <SettingsInlineConfirm confirmLabel={text.resetAllConfirm(fields.length)} onConfirm={() => onSettingsChange((current) => withDefaults(current, fields))}>
          {text.resetAll}
        </SettingsInlineConfirm>
      </div>
      {pages.map((page) => (
        <SettingsGroup key={page} title={pagePath(s.categories, page)}>
          {fields.filter((item) => item.page === page).map((item) => {
            const title = item.title(s);
            const original = defaultText(item, s);
            return (
              <SettingLine
                key={item.key}
                title={title}
                detail={original === null ? text.differs : text.original(original)}
                field={item}
                settings={settings}
                onChange={(patch) => onSettingsChange((current) => ({ ...current, ...patch }))}
                onLocate={() => onOpenRow(page, title)}
                action={
                  <SettingsLinkButton onClick={() => onSettingsChange((current) => withDefaults(current, [item]))}>
                    <span className="changed-settings__reset-label">{text.resetOf(title)}</span>
                    <span aria-hidden="true">{text.reset}</span>
                  </SettingsLinkButton>
                }
              />
            );
          })}
        </SettingsGroup>
      ))}
      <p className="changed-settings__footer">{text.footer}</p>
    </div>
  );
}
