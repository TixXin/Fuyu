import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { useTranslation } from "../../../i18n";
import { isMacOS } from "../../../lib/platform";
import type { IslandForm, IslandSettings } from "../../../lib/settings/types";
import { recenterForNotch } from "../storage";
import { useIslandDock } from "./useIslandDock";

const FORMS = ["top", "pill", "notch", "indicator"] as const satisfies readonly IslandForm[];
const MAC_FORMS = ["auto", ...FORMS] as const satisfies readonly IslandForm[];

export function IslandFormRow({ settings, onSettingsChange }: {
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
}) {
  const { layout: text, position } = useTranslation().settings;
  const { target, onTaskbar } = useIslandDock();
  const offTop = target !== "top";
  const forms = (isMacOS ? MAC_FORMS : FORMS).map((value) => ({ value, label: text.formOptions[value] }));

  return (
    <SettingsRow
      title={text.form}
      hint={offTop ? text.formOffTopHint : isMacOS ? text.formHintMac : text.formHint}
      description={onTaskbar ? position.notOnTaskbar : undefined}
      control={
        <SettingsChoice<IslandForm>
          value={settings.islandForm}
          options={forms}
          ariaLabel={text.form}
          disabled={offTop}
          onChange={(islandForm) => {
            onSettingsChange({ ...settings, islandForm });
            recenterForNotch(islandForm);
          }}
        />
      }
    />
  );
}
