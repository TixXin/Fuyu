import { Timer } from "lucide-react";
import { NoticeSourceRow } from "../../components/settings/NoticeSourceRow";
import { useTranslation } from "../../i18n";
import type { NoticeSourceProps } from "../plugin-kernel/settingsSlots";
import { useBreakReminderSettings } from "./useBreakReminderSettings";
import { useTimerConfig } from "./useTimerConfig";

export function TimerNoticeSource({ onShowPage }: NoticeSourceProps) {
  const text = useTranslation().settings.noticeCenter.timer;
  const [config, update] = useTimerConfig();
  const [breaks] = useBreakReminderSettings();
  return (
    <NoticeSourceRow
      source="timer"
      icon={Timer}
      name={text.name}
      hint={text.hint}
      island={breaks.enabled ? `${text.done} · ${text.breaks}` : text.done}
      sound={{ id: "notice-source-timer-sound", checked: config.sound, onChange: (sound) => update("sound", sound) }}
      onOpen={() => onShowPage("timerAlerts")}
    />
  );
}
