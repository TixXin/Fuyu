import { BatteryCharging, Camera } from "lucide-react";
import { CapsLockSettings } from "../../features/caps-lock/CapsLockSettings";
import { SystemLevelsSettings } from "../../features/system-levels/SystemLevelsSettings";
import { SettingsIconTitle } from "../../components/settings/SettingsIconTitle";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { isBuiltinEnabled, switchBuiltinPlugin } from "../../features/plugin-kernel/builtinSwitches";
import { filterUnavailableWidgetSizes } from "../../features/plugin-kernel/layoutPreviewRegistry";
import { systemAlertRows } from "../../features/plugin-kernel/settingsSlots";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { useBuiltinPlugins } from "../../features/plugin-kernel/useBuiltinPlugins";
import { useLayoutAvailability } from "../../features/plugin-kernel/useLayoutAvailability";
import type { IslandSettings } from "../../lib/settings/types";
import { useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform";
import { useWidgetLibrary } from "./island-layout/useWidgetLibrary";

export function SystemAlertsGroup({ settings, onSettingsChange }: { settings: IslandSettings; onSettingsChange?: (settings: IslandSettings) => void }) {
  const text = useTranslation().settings;
  const plugins = useBuiltinPlugins();
  const library = useWidgetLibrary();
  useLayoutAvailability();
  const widgetSizesOf = library.widgets.length > 0
    ? filterUnavailableWidgetSizes((id: string) => {
        const widget = library.find(id);
        return widget?.available ? widget.sizes : null;
      })
    : undefined;
  const toggle = (id: string, on: boolean) => {
    void switchBuiltinPlugin(id, on).catch((error: unknown) => console.error(`Could not switch the ${id} plugin`, error));
  };
  const icon = { size: 15, strokeWidth: 1.9 };

  return (
    <SettingsGroup title={text.expand.alertsTitle}>
      <SystemLevelsSettings settings={settings} />
      <SettingsToggleRow
        title={<SettingsIconTitle icon={<BatteryCharging {...icon} />}>{text.deviceAlerts.title}</SettingsIconTitle>}
        hint={isMacOS ? text.deviceAlerts.alertsHintMac : text.deviceAlerts.alertsHint}
        checked={isBuiltinEnabled(plugins, "device-events", settings.deviceAlerts)}
        onChange={(on) => toggle("device-events", on)}
      />
      <SlotView slot={systemAlertRows} group="systemAlerts" props={{ settings, onSettingsChange, widgetSizesOf }} />
      <CapsLockSettings />
      <SettingsToggleRow
        title={<SettingsIconTitle icon={<Camera {...icon} />}>{text.deviceUse.indicator}</SettingsIconTitle>}
        hint={text.deviceUse.indicatorHint}
        checked={isBuiltinEnabled(plugins, "device-use", settings.deviceUseIndicator)}
        onChange={(on) => toggle("device-use", on)}
      />
    </SettingsGroup>
  );
}
