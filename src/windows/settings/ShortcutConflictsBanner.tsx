import { ShortcutKeys } from "../../components/controls/ShortcutKeys";
import { SettingsFootnote } from "../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { useTranslation } from "../../i18n";
import type { ShortcutConflict } from "../../lib/shortcut/conflicts";
import { shortcutLabel } from "../../lib/shortcut/shortcut";
import type { SettingsCategory } from "./categories";

export function ShortcutConflictsBanner({
  conflicts,
  onOpenPage,
}: {
  conflicts: readonly ShortcutConflict[];
  onOpenPage: (page: SettingsCategory) => void;
}) {
  const t = useTranslation();
  const text = t.settings.shortcuts;
  if (conflicts.length === 0) return null;

  return (
    <SettingsGroup title={text.conflictsTitle} footer={<SettingsFootnote text={text.conflictsHint} />}>
      {conflicts.map((conflict) => {
        const names = conflict.owners.map((owner) => owner.label).join(text.conflictSeparator);
        const homes = [...new Set(conflict.owners.map((owner) => owner.home).filter((home): home is SettingsCategory => Boolean(home)))];
        return (
          <SettingsRow
            key={conflict.shortcut}
            searchable={false}
            title={<span className="shortcut-control__error" role="alert">{text.conflictUsedBy(names)}</span>}
            control={<ShortcutKeys label={shortcutLabel(conflict.shortcut)} />}
          >
            {homes.length > 0 && (
              <div className="shortcut-conflicts__links">
                {homes.map((home) => (
                  <SettingsLinkButton key={home} onClick={() => onOpenPage(home)}>
                    {t.settings.categories[home]}
                  </SettingsLinkButton>
                ))}
              </div>
            )}
          </SettingsRow>
        );
      })}
    </SettingsGroup>
  );
}
