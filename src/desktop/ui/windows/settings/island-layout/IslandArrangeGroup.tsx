import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { useTranslation } from "../../../i18n";
import { COLLAPSED_CENTER_CONFLICTS, COLLAPSED_TEXT_ALIGNS, NOTCH_WING_ALIGNS } from "../../../lib/settings/settings";
import type { CollapsedCenterConflict, CollapsedTextAlign, IslandSettings, NotchWingAlign } from "../../../lib/settings/types";
import { IslandDockRows } from "../sections/IslandDockRows";
import { IslandFormRow } from "../sections/IslandFormRow";

export function IslandArrangeGroup({ settings, notch, onSettingsChange }: {
  settings: IslandSettings;
  notch: boolean;
  onSettingsChange: (settings: IslandSettings) => void;
}) {
  const text = useTranslation().settings.collapsedItems;
  const arrange = text.arrange;
  const rules = text.rules;

  return (
    <SettingsGroup title={arrange.title}>
      <IslandFormRow settings={settings} onSettingsChange={onSettingsChange} />
      <IslandDockRows settings={settings} onSettingsChange={onSettingsChange} />
      {notch ? (
        <>
          <SettingsRow
            title={arrange.wingAlign}
            hint={arrange.wingAlignHint}
            control={
              <SettingsChoice<NotchWingAlign>
                value={settings.notchWingAlign}
                options={NOTCH_WING_ALIGNS.map((value) => ({ value, label: arrange.wingAlignOptions[value] }))}
                ariaLabel={arrange.wingAlign}
                onChange={(notchWingAlign) => onSettingsChange({ ...settings, notchWingAlign })}
              />
            }
          />
          <SettingsRow
            title={arrange.toCenter}
            hint={arrange.toCenterHint}
            control={<SettingsLinkButton onClick={() => onSettingsChange({ ...settings, islandForm: "top" })}>{arrange.toCenterAction}</SettingsLinkButton>}
          />
        </>
      ) : (
        <>
          <SettingsRow
            title={rules.centerConflict}
            hint={rules.centerConflictHint}
            control={
              <SettingsChoice<CollapsedCenterConflict>
                value={settings.collapsedCenterConflict}
                options={COLLAPSED_CENTER_CONFLICTS.map((value) => ({ value, label: rules.centerConflictOptions[value] }))}
                ariaLabel={rules.centerConflict}
                onChange={(collapsedCenterConflict) => onSettingsChange({ ...settings, collapsedCenterConflict })}
              />
            }
          />
          <SettingsRow
            title={rules.textAlign}
            hint={rules.textAlignHint}
            control={
              <SettingsChoice<CollapsedTextAlign>
                value={settings.collapsedTextAlign}
                options={COLLAPSED_TEXT_ALIGNS.map((value) => ({ value, label: rules.textAlignOptions[value] }))}
                ariaLabel={rules.textAlign}
                onChange={(collapsedTextAlign) => onSettingsChange({ ...settings, collapsedTextAlign })}
              />
            }
          />
        </>
      )}
    </SettingsGroup>
  );
}
