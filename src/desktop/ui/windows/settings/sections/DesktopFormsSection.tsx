import { useId, useState } from "react";
import { SettingsConfirmBar } from "../../../components/settings/SettingsInlineConfirm";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSwitch } from "../../../components/settings/SettingsSwitch";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { useDesktopWidgetsSettings } from "../../../features/desktop-widgets/storage";
import { useTranslation } from "../../../i18n";
import { isMacOS } from "../../../lib/platform";
import { loadIslandPages } from "../../../lib/settings/islandPages";
import { switchSideDocks } from "../../../lib/settings/sideDocks";
import { useSideDocks } from "../../../lib/settings/useSideDocks";
import { useDesktopForms } from "../useDesktopForms";

export function DesktopFormsSection() {
  const text = useTranslation().settings.desktopForms;
  const islandSwitch = useId();
  const { island, notificationsAllowed, failed, switchIsland, allowNotifications } = useDesktopForms();
  const [confirming, setConfirming] = useState(false);
  const { settings: widgets, save: saveWidgets } = useDesktopWidgetsSettings();
  const { settings: sideDocks, save: saveSideDocks } = useSideDocks();
  const asking = confirming && island;
  const offNote = isMacOS ? text.islandOffMac : text.islandOff;
  const warning = isMacOS ? text.confirmMac : text.confirm;

  return (
    <SettingsGroup title={text.title}>
      <SettingsRow
        title={text.island}
        hint={text.islandHint}
        description={failed ? text.switchFailed : island ? undefined : offNote}
        labelFor={islandSwitch}
        control={(
          <SettingsSwitch
            id={islandSwitch}
            checked={island && !asking}
            onChange={() => {
              setConfirming(island && !asking);
              if (!island) void switchIsland(true);
            }}
          />
        )}
      >
        {asking ? (
          <SettingsConfirmBar
            message={notificationsAllowed ? warning : `${warning} ${text.confirmSilent}`}
            confirmLabel={text.confirmAction}
            onConfirm={() => {
              setConfirming(false);
              void switchIsland(false);
            }}
            onCancel={() => setConfirming(false)}
          />
        ) : null}
      </SettingsRow>
      {notificationsAllowed || (island && !asking) ? null : (
        <SettingsRow
          title={text.notificationsTitle}
          description={text.notificationsMissing}
          indent
          searchable={false}
          control={<SettingsLinkButton onClick={() => void allowNotifications()}>{text.notificationsAllow}</SettingsLinkButton>}
        />
      )}
      <SettingsToggleRow
        title={text.widgets}
        description={widgets.enabled && widgets.widgets.length === 0 ? text.widgetsEmpty : undefined}
        checked={widgets.enabled}
        onChange={(enabled) => saveWidgets((current) => ({ ...current, enabled }))}
      />
      <SettingsToggleRow
        title={text.sideDocks}
        hint={text.sideDocksHint}
        checked={sideDocks.left.enabled || sideDocks.right.enabled}
        onChange={(on) => saveSideDocks(switchSideDocks(sideDocks, on, loadIslandPages()))}
      />
    </SettingsGroup>
  );
}
