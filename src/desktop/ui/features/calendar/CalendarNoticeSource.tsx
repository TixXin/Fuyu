import { CalendarDays } from "lucide-react";
import { NoticeSourceRow } from "../../components/settings/NoticeSourceRow";
import { useTranslation } from "../../i18n";
import type { NoticeSourceProps } from "../plugin-kernel/settingsSlots";
import { recallNoticeSource, rememberNoticeSource } from "../../lib/notice-pause/storage";
import { DEFAULT_SETTINGS } from "../../lib/settings/settingsDefaults";
import type { IslandSettings } from "../../lib/settings/types";
import { useCalendarPrefs } from "./useCalendarPrefs";

type CalendarNotices = { minutes: IslandSettings["calendarRemindMinutes"]; banner: boolean; holiday: boolean };

const ON: CalendarNotices = { minutes: DEFAULT_SETTINGS.calendarRemindMinutes, banner: true, holiday: true };
const OFF: CalendarNotices = { minutes: 0, banner: false, holiday: false };

export function CalendarNoticeSource({ settings, onSettingsChange, onShowPage }: NoticeSourceProps) {
  const text = useTranslation().settings.noticeCenter.calendar;
  const [prefs, setPrefs] = useCalendarPrefs();
  const island = [
    settings.calendarRemindMinutes > 0 ? text.countdown : "",
    prefs.bannerEnabled ? text.meeting : "",
    prefs.holidayEveReminder ? text.holiday : "",
  ].filter(Boolean).join(" · ");
  const switchAll = (on: boolean) => {
    if (!on) rememberNoticeSource("calendar", { minutes: settings.calendarRemindMinutes, banner: prefs.bannerEnabled, holiday: prefs.holidayEveReminder });
    const next = on ? recallNoticeSource("calendar", ON) : OFF;
    onSettingsChange({ ...settings, calendarRemindMinutes: next.minutes });
    setPrefs((current) => ({ ...current, bannerEnabled: next.banner, holidayEveReminder: next.holiday }));
  };
  return (
    <NoticeSourceRow
      source="calendar"
      icon={CalendarDays}
      name={text.name}
      hint={text.hint}
      island={island}
      islandSwitch={{ id: "notice-source-calendar-island", checked: island !== "", onChange: switchAll }}
      onOpen={() => onShowPage("calendarAlerts")}
    />
  );
}
