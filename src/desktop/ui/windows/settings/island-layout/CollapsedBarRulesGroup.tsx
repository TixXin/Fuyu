import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../../i18n";
import type { IslandSettings } from "../../../lib/settings/types";

export function CollapsedBarRulesGroup({
  settings,
  notch,
  onSettingsChange,
  onOpenSizes,
}: {
  settings: IslandSettings;
  notch: boolean;
  onSettingsChange: (settings: IslandSettings) => void;
  onOpenSizes: () => void;
}) {
  const rules = useTranslation().settings.collapsedItems.rules;

  return (
    <SettingsGroup title={rules.title}>
      <SettingsToggleRow
        title={rules.showQuietButton}
        hint={rules.showQuietButtonHint}
        checked={settings.collapsedShowQuietButton}
        onChange={(collapsedShowQuietButton) => onSettingsChange({ ...settings, collapsedShowQuietButton })}
      />
      <SettingsRow
        searchable={false}
        title={rules.sizeNotch}
        hint={notch ? rules.sizeNotchHint : undefined}
        control={<SettingsLinkButton onClick={onOpenSizes}>{rules.openSizes}</SettingsLinkButton>}
      />
    </SettingsGroup>
  );
}
