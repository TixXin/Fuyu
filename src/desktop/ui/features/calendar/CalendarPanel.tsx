import { useEffect, useMemo, useState } from "react";
import { ListTodo, RefreshCcw, Settings, Video } from "lucide-react";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { getLocalDateString } from "../../utils/date";
import type { CalendarEvent, CalendarSnapshot } from "./api";
import type { NativeError } from "../../i18n/nativeError";
import { CalendarEmpty } from "./CalendarEmpty";
import { CalendarProblems } from "./CalendarProblems";
import { CalendarMonth } from "./CalendarMonth";
import { CalendarTodoInput } from "./CalendarTodoInput";
import { CalendarWeek } from "./CalendarWeek";
import { prepareCalendarEvents, resolveCalendarColor, type AgendaRange } from "./calendarPrefs";
import { eventCalendars } from "./dedup.ts";
import { nextHolidayBreak } from "./holidayBreaks.ts";
import { joinCalendarMeeting } from "./joinMeeting";
import { chineseDay } from "../../utils/lunar.ts";
import { agendaDayStarts, effectiveWeekStart, eventsOn, isRead, monthStart, namesTheDay, nextDay, nextSpecialDay, startOfDay } from "./monthView.ts";
import { internationalFestival } from "./worldFestivals.ts";
import { SCHEDULED_TODO_UID, scheduledTodoEvents } from "./todoEvents";
import { clockTime } from "./upcoming";
import { useCalendarPrefs } from "./useCalendarPrefs";
import { failedProblems, onlySyncing } from "./syncStatus";
import { weekStartOf } from "./weekView.ts";
import "./CalendarPanel.css";
import "./CalendarOnyx.css";

export function CalendarPanel({
  snapshot,
  failure = null,
  now,
  onRefresh,
  onOpenSettings,
  todos,
  initialDay = null,
}: {
  snapshot: CalendarSnapshot;
  failure?: NativeError | string | null;
  now: number;
  onRefresh: () => void;
  onOpenSettings: () => void;
  todos?: { scheduled: readonly { id: string; title: string; date: string }[]; onAdd: (title: string, date: string) => void };
  initialDay?: number | null;
}) {
  const t = useTranslation();
  const text = t.calendar;
  const errorText = useErrorText();
  const { locale } = useLocale();
  const lunar = locale === "zh-CN";
  const [prefs, setPrefs] = useCalendarPrefs();
  const today = startOfDay(now);
  const [picked, setPicked] = useState<number | null>(() => (initialDay !== null && initialDay !== today ? initialDay : null));
  const [month, setMonth] = useState<number | null>(null);
  const [weekOrigin, setWeekOrigin] = useState<number | null>(null);
  const [unfoldedDays, setUnfoldedDays] = useState<ReadonlySet<number>>(() => new Set());
  const selected = picked ?? today;
  const shownMonth = month ?? monthStart(selected);
  const weekStartsOn = effectiveWeekStart(prefs.weekStartsOn, locale);
  const shownWeek = weekOrigin ?? weekStartOf(selected, weekStartsOn);
  const todoList = t.island.todoList;
  const scheduled = todos?.scheduled;
  const events = useMemo(() => {
    const merged = scheduled?.length
      ? [...snapshot.events, ...scheduledTodoEvents(scheduled, todoList, prefs.includeTimedTodos)].sort((a, b) => a.startMs - b.startMs)
      : snapshot.events;
    return prepareCalendarEvents(merged, prefs);
  }, [prefs, scheduled, snapshot.events, todoList]);

  useEffect(() => {
    onRefresh();
  }, [onRefresh]);

  const noSources = !failure && snapshot.sourceCount === 0 && snapshot.events.length === 0;
  const syncing = !failure && onlySyncing(snapshot);
  const failed = failedProblems(snapshot);
  const status = failure ? "" : syncing ? text.syncing : failed.length > 0 ? text.problems(failed.length) : snapshot.fetchedAt ? text.updatedAt(clockTime(snapshot.fetchedAt)) : "";

  const select = (day: number) => {
    setPicked(day === today ? null : day);
    setMonth(null);
    setWeekOrigin(null);
  };
  const pickFromWeek = (day: number) => {
    select(day);
    setPrefs({ ...prefs, agendaRange: "twoDays" });
  };
  const toggleDayFold = (day: number) => {
    setUnfoldedDays((current) => {
      const next = new Set(current);
      if (next.has(day)) next.delete(day);
      else next.add(day);
      return next;
    });
  };
  const subtitle = (day: number) => {
    const date = new Date(day);
    const world = prefs.showInternationalFestivals ? internationalFestival(date, locale) : null;
    const holiday = day === today ? nextHolidayBreak(events, date) : null;
    if (!lunar) {
      return [world, holiday ? text.holidayIn(holiday.name, holiday.days, holiday.length) : ""].filter(Boolean).join(" · ");
    }
    const chinese = chineseDay(date);
    const named = chinese.festival ?? chinese.term ?? chinese.memorial ?? world;
    const coming = day === today && !named ? nextSpecialDay(day) : null;
    return [
      chinese.lunar,
      named,
      coming ? text.daysUntil(coming.name, coming.days) : "",
      holiday ? text.holidayIn(holiday.name, holiday.days, holiday.length) : "",
    ].filter(Boolean).join(" · ");
  };
  const tomorrow = nextDay(today);
  const days = agendaDayStarts(today, selected, prefs.agendaRange).map((day) => ({
    day,
    label: day === today
      ? `${text.today} · ${text.dayTitle(new Date(day))}`
      : day === tomorrow
        ? `${text.tomorrow} · ${text.dayTitle(new Date(tomorrow))}`
        : text.dayTitle(new Date(day)),
  }));
  const sevenDays = prefs.agendaRange === "sevenDays";
  const weekMode = prefs.agendaRange === "week";
  const rangeOptions: ReadonlyArray<{ value: AgendaRange; label: string }> = [
    { value: "twoDays", label: text.rangeTwoDays },
    { value: "sevenDays", label: text.rangeSevenDays },
    { value: "week", label: text.rangeWeek },
  ];

  const row = (event: CalendarEvent) => {
    const past = event.endMs <= now;
    const running = event.startMs <= now && now < event.endMs;
    const todo = event.uid.startsWith(SCHEDULED_TODO_UID);
    const time = event.allDay ? (todo ? text.todo : text.allDay) : `${clockTime(event.startMs)}–${clockTime(event.endMs)}`;
    const sources = todo ? [] : eventCalendars(event);
    const merged = sources.length > 1;
    const colors = todo
      ? []
      : sources
          .map((name) => resolveCalendarColor(name, prefs.calendarColors, snapshot.calendarColors))
          .filter((value): value is string => value !== null);
    const mergedTitle = merged ? text.mergedSourcesLabel(sources) : undefined;
    return (
      <li key={`${event.uid}:${event.startMs}`} className={`calendar-event${past ? " calendar-event--past" : ""}${running && !event.allDay ? " calendar-event--now" : ""}${todo ? " calendar-event--todo" : ""}`}>
        <span className="calendar-event__time">{todo && <ListTodo size={12} strokeWidth={2.2} aria-label={text.todo} />}{time}</span>
        <span className="calendar-event__main">
          <span className="calendar-event__title">{event.title || text.untitled}</span>
          <span className="calendar-event__place" title={mergedTitle}>
            {merged ? (
              <>
                {colors.map((dotColor, index) => (
                  <span key={index} className="calendar-event__dot" style={{ backgroundColor: dotColor }} aria-hidden="true" />
                ))}
                {event.location && <span className="calendar-event__location">{event.location}</span>}
                <span className="calendar-event__sources" aria-label={mergedTitle}>
                  {sources.join(" · ")}
                </span>
              </>
            ) : (
              <>
                {colors[0] && <span className="calendar-event__dot" style={{ backgroundColor: colors[0] }} aria-hidden="true" />}
                {[event.location, event.calendar].filter(Boolean).join(" · ")}
              </>
            )}
          </span>
        </span>
        {event.meetingLink && !past && (
          <button
            className="calendar-event__join"
            type="button"
            aria-label={text.joinLabel(event.title || text.untitled)}
            onClick={() => joinCalendarMeeting(event.meetingLink!, prefs.pauseMediaOnJoin)}
          >
            <Video size={13} strokeWidth={2.4} aria-hidden="true" />
            {text.join}
          </button>
        )}
      </li>
    );
  };

  return (
    <section className={`calendar-panel${weekMode ? " calendar-panel--week" : ""}`} aria-label={text.title}>
      <div className="calendar-panel__list">
        <div className="calendar-panel__head">
          <span
            className="calendar-panel__status"
            title={failed.length > 0 ? failed.map((problem) => `${problem.name || text.unknownCalendar}: ${errorText(problem.message)}`).join("\n") : undefined}
          >
            {status}
          </span>
          <div className="calendar-panel__ranges" role="group" aria-label={text.viewSwitchLabel}>
            {rangeOptions.map((option) => (
              <button
                key={option.value}
                className={`calendar-panel__range${prefs.agendaRange === option.value ? " calendar-panel__range--active" : ""}`}
                type="button"
                aria-pressed={prefs.agendaRange === option.value}
                onClick={() => {
                  setWeekOrigin(null);
                  setPrefs({ ...prefs, agendaRange: option.value });
                }}
              >
                {option.label}
              </button>
            ))}
          </div>
          <button className="calendar-panel__icon" type="button" aria-label={text.refresh} onClick={onRefresh}>
            <RefreshCcw size={14} strokeWidth={2.2} aria-hidden="true" />
          </button>
          <button className="calendar-panel__icon" type="button" aria-label={text.openSettings} onClick={onOpenSettings}>
            <Settings size={14} strokeWidth={2.2} aria-hidden="true" />
          </button>
        </div>
        <CalendarProblems snapshot={snapshot} failure={failure} onRefresh={onRefresh} onOpenSettings={onOpenSettings} />
        {noSources && <CalendarEmpty onAdded={onRefresh} onOpenSettings={onOpenSettings} />}
        {weekMode ? (
          <CalendarWeek
            weekStart={shownWeek}
            today={today}
            selected={selected}
            now={now}
            events={events}
            snapshot={snapshot}
            prefs={prefs}
            weekStartsOn={weekStartsOn}
            onShiftWeek={setWeekOrigin}
            onBackToToday={() => select(today)}
            onPickDay={pickFromWeek}
          />
        ) : (
          <div className="calendar-panel__days">
            {days.map(({ day, label }) => {
              const dayEvents = eventsOn(events, day).filter((event) => !namesTheDay(event));
              const allDayEvents = prefs.foldAllDay ? dayEvents.filter((event) => event.allDay) : [];
              const timedEvents = prefs.foldAllDay ? dayEvents.filter((event) => !event.allDay) : [];
              const canFold = prefs.foldAllDay && allDayEvents.length > 1;
              const expanded = unfoldedDays.has(day);
              const read = snapshot.fromMs === 0 || isRead(snapshot, day);
              const sub = subtitle(day);
              const showTodoInput = Boolean(todos) && day >= today && (!sevenDays || day === selected);
              return (
                <div key={day} className="calendar-day">
                  <h3 className="calendar-day__label">{label}</h3>
                  {sub && <p className="calendar-day__lunar">{sub}</p>}
                  {dayEvents.length > 0 ? (
                    <ul className="calendar-day__events">
                      {canFold ? (
                        <>
                          {(expanded ? allDayEvents : [allDayEvents[0]]).map(row)}
                          <li className="calendar-day__fold-item">
                            <button
                              className="calendar-day__fold"
                              type="button"
                              aria-expanded={expanded}
                              onClick={() => toggleDayFold(day)}
                            >
                              {expanded ? text.foldAllDay : text.moreAllDay(allDayEvents.length - 1)}
                            </button>
                          </li>
                          {timedEvents.map(row)}
                        </>
                      ) : (
                        dayEvents.map(row)
                      )}
                    </ul>
                  ) : noSources || failure ? null : (
                    <p className="calendar-day__empty">{syncing ? text.syncingDay : read ? text.nothing : text.notRead}</p>
                  )}
                  {showTodoInput && <CalendarTodoInput label={label} onAdd={(title) => todos!.onAdd(title, getLocalDateString(new Date(day)))} />}
                </div>
              );
            })}
          </div>
        )}
      </div>
      {!weekMode && (
        <CalendarMonth
          month={shownMonth}
          today={today}
          selected={selected}
          events={events}
          showWeekNumbers={prefs.showWeekNumbers}
          showInternationalFestivals={prefs.showInternationalFestivals}
          weekStartsOn={weekStartsOn}
          onSelect={select}
          onMonth={(delta) => setMonth(monthStart(shownMonth, delta))}
        />
      )}
    </section>
  );
}
