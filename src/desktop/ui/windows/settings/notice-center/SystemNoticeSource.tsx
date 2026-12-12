import { Volume2 } from "lucide-react";
import { NoticeSourceRow } from "../../../components/settings/NoticeSourceRow";
import { isBuiltinEnabled } from "../../../features/plugin-kernel/builtinSwitches";
import type { NoticeSourceProps } from "../../../features/plugin-kernel/settingsSlots";
import { useBuiltinPlugins } from "../../../features/plugin-kernel/useBuiltinPlugins";
import { useTranslation } from "../../../i18n";

export function SystemNoticeSource({ settings, onShowPage }: NoticeSourceProps) {
  const text = useTranslation().settings.noticeCenter.system;
  const plugins = useBuiltinPlugins();
  const count = [
    isBuiltinEnabled(plugins, "system-levels", settings.levelPopup),
    isBuiltinEnabled(plugins, "device-events", settings.deviceAlerts),
    isBuiltinEnabled(plugins, "caps-lock", false),
    isBuiltinEnabled(plugins, "device-use", settings.deviceUseIndicator),
  ].filter(Boolean).length;
  return (
    <NoticeSourceRow
      source="system"
      icon={Volume2}
      name={text.name}
      hint={text.hint}
      island={count > 0 ? text.island(count) : ""}
      onOpen={() => onShowPage("behaviorAlerts")}
    />
  );
}
