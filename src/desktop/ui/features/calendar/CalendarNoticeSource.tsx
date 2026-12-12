import { CalendarDays } from "lucide-react";
import { NoticeSourceRow } from "../../components/settings/NoticeSourceRow";
import { useTranslation } from "../../i18n";
import type { NoticeSourceProps } from "../plugin-kernel/settingsSlots";
import { useCalendarPrefs } from "./useCalendarPrefs";

export function CalendarNoticeSource({ settings, onShowPage }: NoticeSourceProps) {
  const text = useTranslation().settings.noticeCenter.calendar;
  const [prefs] = useCalendarPrefs();
  const island = [
    settings.calendarRemindMinutes > 0 ? text.countdown : "",
    prefs.bannerEnabled ? text.meeting : "",
    prefs.holidayEveReminder ? text.holiday : "",
  ].filter(Boolean).join(" · ");
  return <NoticeSourceRow source="calendar" icon={CalendarDays} name={text.name} hint={text.hint} island={island} onOpen={() => onShowPage("calendarAlerts")} />;
}
