import { useMemo } from "react";
import { ShortcutKeys } from "../../../components/controls/ShortcutKeys";
import { ShortcutProblemLine } from "../../../components/controls/ShortcutProblemLine";
import { SettingsFootnote } from "../../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { useTranslation } from "../../../i18n";
import { loadSettings } from "../../../lib/settings/storage";
import { shortcutLabel } from "../../../lib/shortcut/shortcut";
import { useShortcutOwners } from "../../../lib/shortcut/useShortcutOwners";
import { APPROVAL_HOTKEYS } from "./api";
import { approvalLabel } from "./approvalLabel";

export function ApprovalShortcutsGroup({ active }: { active: boolean }) {
  const t = useTranslation();
  const shortcutsText = t.settings.shortcuts;
  const islandSettings = useMemo(() => loadSettings(), []);
  const { takenBy } = useShortcutOwners(islandSettings);

  return (
    <SettingsGroup title={shortcutsText.approvalTitle} footer={<SettingsFootnote text={shortcutsText.approvalHint} />}>
      {APPROVAL_HOTKEYS.map(({ action, shortcut }) => {
        const owner = active ? takenBy(shortcut, `approval:${action}`) : null;
        return (
          <SettingsRow
            key={action}
            searchable={false}
            title={approvalLabel(t, action)}
            control={<ShortcutKeys label={shortcutLabel(shortcut)} />}
          >
            {owner ? <ShortcutProblemLine message={shortcutsText.duplicateFixed(shortcutLabel(shortcut), owner)} /> : null}
          </SettingsRow>
        );
      })}
    </SettingsGroup>
  );
}
