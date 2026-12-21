import { useEffect, useId, useMemo, useState } from "react";
import { SettingsConfirmBar } from "../../../components/settings/SettingsInlineConfirm";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSwitch } from "../../../components/settings/SettingsSwitch";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { builtinSwitchesSettled, subscribeBuiltinSwitchesReady } from "../../../features/plugin-kernel/builtinSwitches";
import {
  saveDesktopCanvasSettingsLocal,
  setNativeDesktopCanvasEnabled,
} from "../../../features/plugin-kernel/desktopCanvasEnable";
import { useDormantSlots } from "../../../features/plugin-kernel/dormantSlots";
import { desktopFormRows } from "../../../features/plugin-kernel/settingsSlots";
import { SlotView } from "../../../features/plugin-kernel/SlotView";
import { useBuiltinPlugins } from "../../../features/plugin-kernel/useBuiltinPlugins";
import { useSlotEntries } from "../../../features/plugin-kernel/useSlotEntries";
import { useErrorText, useTranslation } from "../../../i18n";
import { isMacOS } from "../../../lib/platform";
import { loadIslandPages } from "../../../lib/settings/islandPages";
import { switchSideDocks } from "../../../lib/settings/sideDocks";
import { useSideDocks } from "../../../lib/settings/useSideDocks";
import { marketClient } from "../pluginMarketActions";
import { useDesktopForms } from "../useDesktopForms";
import {
  installAndEnableBaseDesktopWidgets,
  shouldShowDesktopWidgetsInstallRow,
} from "./desktopFormsInstall";

export function DesktopFormsSection() {
  const text = useTranslation().settings.desktopForms;
  const errorText = useErrorText();
  const islandSwitch = useId();
  const { island, notificationsAllowed, failed, switchIsland, allowNotifications } = useDesktopForms();
  const [confirming, setConfirming] = useState(false);
  const { settings: sideDocks, save: saveSideDocks } = useSideDocks();
  const formEntries = useSlotEntries(desktopFormRows);
  const dormant = useDormantSlots();
  const builtins = useBuiltinPlugins();
  const [settled, setSettled] = useState(() => builtinSwitchesSettled());
  const [installedIds, setInstalledIds] = useState<ReadonlySet<string> | null>(null);
  const [installingWidgets, setInstallingWidgets] = useState(false);
  const [installError, setInstallError] = useState<string | null>(null);

  useEffect(() => {
    if (settled) return;
    return subscribeBuiltinSwitchesReady(() => setSettled(true));
  }, [settled]);

  const formRowCount = useMemo(
    () => formEntries.filter((entry) => entry.category === "desktopForms").length,
    [formEntries],
  );
  const dormantIds = useMemo(() => new Set(dormant.map((entry) => entry.plugin)), [dormant]);

  useEffect(() => {
    if (formRowCount > 0) return;
    let alive = true;
    const syncCatalog = () => {
      void marketClient
        .catalog()
        .then((snap) => {
          if (alive) setInstalledIds(new Set(snap.installed.map((item) => item.id)));
        })
        .catch(() => {
          if (alive) setInstalledIds(new Set());
        });
    };
    syncCatalog();
    const off = marketClient.on("changed", syncCatalog);
    return () => {
      alive = false;
      off();
    };
  }, [formRowCount]);

  const showInstallRow = shouldShowDesktopWidgetsInstallRow({
    formRowCount,
    builtins,
    builtinsSettled: settled,
    installedPluginIds: installedIds,
    dormantPluginIds: dormantIds,
  });

  const handleInstallWidgets = async () => {
    if (installingWidgets) return;
    setInstallingWidgets(true);
    setInstallError(null);
    try {
      await installAndEnableBaseDesktopWidgets({
        installMarket: (params) => marketClient.installMarket(params),
        refreshMarket: () => marketClient.refresh(),
        saveDesktopWidgets: saveDesktopCanvasSettingsLocal,
        enableNativeDesktopWidgets: (open, monitorKey, monitorKeys) =>
          setNativeDesktopCanvasEnabled(open, monitorKey, monitorKeys),
      });
    } catch (error) {
      setInstallError(errorText(error));
    } finally {
      setInstallingWidgets(false);
    }
  };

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
      <SlotView slot={desktopFormRows} group="desktopForms" props={{}} />
      {showInstallRow ? (
        <SettingsRow
          title={text.widgets}
          hint={text.widgetsInstallHint}
          description={installError ?? undefined}
          searchable={false}
          control={(
            <SettingsLinkButton
              disabled={installingWidgets}
              onClick={() => void handleInstallWidgets()}
            >
              {installingWidgets ? text.widgetsInstalling : text.widgetsInstallAction}
            </SettingsLinkButton>
          )}
        />
      ) : null}
      <SettingsToggleRow
        title={text.sideDocks}
        hint={text.sideDocksHint}
        checked={sideDocks.left.enabled || sideDocks.right.enabled}
        onChange={(on) => saveSideDocks(switchSideDocks(sideDocks, on, loadIslandPages()))}
      />
    </SettingsGroup>
  );
}
