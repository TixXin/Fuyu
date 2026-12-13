import { Volume2 } from "lucide-react";
import { NoticeSourceRow } from "../../../components/settings/NoticeSourceRow";
import { isBuiltinEnabled, switchBuiltinPlugin } from "../../../features/plugin-kernel/builtinSwitches";
import type { NoticeSourceProps } from "../../../features/plugin-kernel/settingsSlots";
import { useBuiltinPlugins } from "../../../features/plugin-kernel/useBuiltinPlugins";
import { useTranslation } from "../../../i18n";
import { recallNoticeSource, rememberNoticeSource } from "../../../lib/notice-pause/storage";

const ON = { "system-levels": true, "device-events": true, "caps-lock": false, "device-use": true };
const OFF: typeof ON = { "system-levels": false, "device-events": false, "caps-lock": false, "device-use": false };

export function SystemNoticeSource({ settings, onShowPage }: NoticeSourceProps) {
  const text = useTranslation().settings.noticeCenter.system;
  const plugins = useBuiltinPlugins();
  const on = {
    "system-levels": isBuiltinEnabled(plugins, "system-levels", settings.levelPopup),
    "device-events": isBuiltinEnabled(plugins, "device-events", settings.deviceAlerts),
    "caps-lock": isBuiltinEnabled(plugins, "caps-lock", false),
    "device-use": isBuiltinEnabled(plugins, "device-use", settings.deviceUseIndicator),
  };
  const count = Object.values(on).filter(Boolean).length;
  const switchAll = async (next: boolean) => {
    if (!next) rememberNoticeSource("system", on);
    const wanted = next ? recallNoticeSource("system", ON) : OFF;
    try {
      for (const id of Object.keys(ON) as (keyof typeof ON)[]) if (on[id] !== wanted[id]) await switchBuiltinPlugin(id, wanted[id]);
    } catch (error) {
      console.error("Failed to switch the system alerts", error);
    }
  };
  return (
    <NoticeSourceRow
      source="system"
      icon={Volume2}
      name={text.name}
      hint={text.hint}
      island={count > 0 ? text.island(count) : ""}
      islandSwitch={{ id: "notice-source-system-island", checked: count > 0, onChange: (next) => void switchAll(next) }}
      onOpen={() => onShowPage("behaviorAlerts")}
    />
  );
}
