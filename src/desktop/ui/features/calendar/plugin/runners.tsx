import { useEffect, useMemo, useRef } from "react";
import { useTranslation } from "../../../i18n";
import type { IntegrationHealthEntry } from "../../../lib/integration-health/health";
import { useIntegrationHealthNotices } from "../../../lib/integration-health/useIntegrationHealthNotices";
import { islandNoticesV1 } from "../../../lib/island-notices/service";
import type { IslandContribution } from "../../plugin-kernel/islandContributions";
import { windowServices } from "../../plugin-kernel/services";
import { defineSlot } from "../../plugin-kernel/slots";
import { useIslandAction, useIslandContributions } from "../../plugin-kernel/useIslandContributions";
import { useNoticePause } from "../../../lib/notice-pause/useNoticePause";
import { useTextRanks } from "../../plugin-kernel/useTextRanks";
import type { LyricsIslandPriority } from "../../../lib/settings/lyricsSettings";
import { listenCalendarJoinShortcut } from "../api";
import { joinCalendarMeeting } from "../joinMeeting";
import { todoEvents } from "../todoEvents";
import { useCalendar } from "../useCalendar";
import { useCalendarPrefs } from "../useCalendarPrefs";
import { useHolidayEve } from "../useHolidayEve";
import { useMeetingBanner } from "../useMeetingBanner";
import { useTodoLink } from "../useTodoLink";
import { requestCalendarDay } from "./dayRequest";
import { calendarState, meetingBannerState, meetingState, todoLinkState } from "./islandState";
import { resolveJoinShortcutTarget } from "./joinShortcut";
import { useMeetingContributions } from "./meetingLines";
import { OWNER } from "./owner.ts";
import { OPEN_CALENDAR_ACTION } from "./widgets.ts";

type RunnerProps = {
  barText: boolean;
  settings: { todoEnabled: boolean; calendarEnabled: boolean; calendarRemindMinutes: number; calendarShowTitle: boolean; lyricsIslandPriority: LyricsIslandPriority };
  openIslandPage: (page: "calendar") => void;
  openSettings?: (section?: "calendar") => void;
};

const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");
const notices = windowServices.get(islandNoticesV1);

function CalendarRunner({ barText, settings, openIslandPage, openSettings }: RunnerProps) {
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
  const healthEntries = useMemo<IntegrationHealthEntry[]>(() => {
    const map = calendar.snapshot.health;
    if (!map) return [];
    const names = new Map(calendar.snapshot.problems.map((problem) => [problem.sourceId, problem.name]));
    return Object.entries(map).map(([sourceId, health]) => ({
      sourceKey: `calendar:${sourceId}`,
      label: names.get(sourceId) || t.island.calendar,
      health,
    }));
  }, [calendar.snapshot.health, calendar.snapshot.problems, t.island.calendar]);
  useIntegrationHealthNotices({
    pluginId: OWNER,
    section: "calendar",
    entries: healthEntries,
    notices,
    onOpenSettings: () => openSettings?.("calendar"),
    enabled: settings.calendarEnabled,
  });
  useIslandAction(OPEN_CALENDAR_ACTION, settings.calendarEnabled ? (day) => {
    requestCalendarDay(typeof day === "number" ? day : null);
    openIslandPage("calendar");
  } : null);
  const { upcoming } = calendar;
  const joinContext = useRef({
    enabled: settings.calendarEnabled,
    upcoming,
    pauseMediaOnJoin: prefs.pauseMediaOnJoin,
  });
  joinContext.current = {
    enabled: settings.calendarEnabled,
    upcoming,
    pauseMediaOnJoin: prefs.pauseMediaOnJoin,
  };

  useEffect(() => {
    let disposed = false;
    let stop: (() => void) | null = null;
    void listenCalendarJoinShortcut(() => {
      const target = resolveJoinShortcutTarget(joinContext.current);
      if (target) {
        joinCalendarMeeting(target.link, target.pauseMedia);
      }
    })
      .then((unlisten) => {
        if (disposed) unlisten();
        else stop = unlisten;
      })
      .catch((error: unknown) => console.error("Failed to listen for the calendar join shortcut", error));
    return () => {
      disposed = true;
      stop?.();
    };
  }, []);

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
  useHolidayEve(settings.calendarEnabled && prefs.holidayEveReminder, calendar.snapshot.events, calendar.now);
  const { paused } = useNoticePause();
  const banner = useMeetingBanner(settings.calendarEnabled && !paused, calendar.snapshot.events, calendar.now, prefs, settings.calendarShowTitle);
  meetingBannerState.useProvide(banner);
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
    if (banner) {
      next.push({ kind: "notice", item: "calendar.banner" }, { kind: "reveal", reveal: "allowed" });
    }
    return next;
  }, [banner, lineContributions, meeting, t]);
  useIslandContributions(OWNER, "calendar.meeting", contributions);
  return null;
}

runnerSlot.add({ id: "calendar.runner", component: CalendarRunner }, OWNER);
