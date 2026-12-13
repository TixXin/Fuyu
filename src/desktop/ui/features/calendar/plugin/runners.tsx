import { useMemo } from "react";
import { useTranslation } from "../../../i18n";
import type { IslandContribution } from "../../plugin-kernel/islandContributions";
import { defineSlot } from "../../plugin-kernel/slots";
import { useIslandAction, useIslandContributions } from "../../plugin-kernel/useIslandContributions";
import { useTextRanks } from "../../plugin-kernel/useTextRanks";
import type { LyricsIslandPriority } from "../../../lib/settings/lyricsSettings";
import { todoEvents } from "../todoEvents";
import { useCalendar } from "../useCalendar";
import { useCalendarPrefs } from "../useCalendarPrefs";
import { useTodoLink } from "../useTodoLink";
import { requestCalendarDay } from "./dayRequest";
import { calendarState, meetingState, todoLinkState } from "./islandState";
import { useMeetingContributions } from "./meetingLines";
import { OWNER } from "./owner.ts";
import { OPEN_CALENDAR_ACTION } from "./widgets.ts";

type RunnerProps = {
  barText: boolean;
  settings: { todoEnabled: boolean; calendarEnabled: boolean; calendarRemindMinutes: number; calendarShowTitle: boolean; lyricsIslandPriority: LyricsIslandPriority };
  openIslandPage: (page: "calendar") => void;
};

const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");

function CalendarRunner({ barText, settings, openIslandPage }: RunnerProps) {
  const t = useTranslation();
  const [prefs] = useCalendarPrefs();
  const link = useTodoLink(settings.todoEnabled);
  todoLinkState.useProvide(link);
  const todos = link?.todos;
  const timedTodos = useMemo(
    () => (todos && prefs.includeTimedTodos ? todoEvents(todos, Date.now(), t.island.todoList) : []),
    [prefs.includeTimedTodos, t, todos],
  );
  const calendar = useCalendar(settings.calendarEnabled, settings.calendarRemindMinutes, timedTodos, prefs);
  calendarState.useProvide(calendar);
  useIslandAction(OPEN_CALENDAR_ACTION, settings.calendarEnabled ? (day) => {
    requestCalendarDay(typeof day === "number" ? day : null);
    openIslandPage("calendar");
  } : null);
  const { upcoming } = calendar;
  const meeting = useMemo(
    () =>
      upcoming && settings.calendarEnabled
        ? {
            upcoming,
            showTitle: settings.calendarShowTitle,
            format: prefs.countdownFormat,
            pauseMediaOnJoin: prefs.pauseMediaOnJoin,
          }
        : null,
    [prefs.countdownFormat, prefs.pauseMediaOnJoin, settings.calendarEnabled, settings.calendarShowTitle, upcoming],
  );
  meetingState.useProvide(meeting);
  const ranks = useTextRanks(settings.lyricsIslandPriority);
  const lineContributions = useMeetingContributions(meeting, barText, ranks.meeting);
  const contributions = useMemo<IslandContribution[]>(() => {
    const next: IslandContribution[] = [...lineContributions];
    if (meeting) {
      const minutes = meeting.upcoming.minutes;
      const urgent = minutes <= 5;
      const title = meeting.showTitle ? (meeting.upcoming.event.title.trim() || t.island.calendar) : t.island.calendar;
      const subtitle = minutes <= 0 ? t.islandWidgets.content.meetingNow : t.islandWidgets.content.meetingIn(minutes);
      next.push({
        kind: "hoverCard",
        id: `meeting:${meeting.upcoming.event.uid}`,
        category: "meeting",
        priority: urgent ? 85 : 60,
        urgent,
        page: "calendar",
        title,
        subtitle,
      });
    }
    return next;
  }, [lineContributions, meeting, t]);
  useIslandContributions(OWNER, "calendar.meeting", contributions);
  return null;
}

runnerSlot.add({ id: "calendar.runner", component: CalendarRunner }, OWNER);
