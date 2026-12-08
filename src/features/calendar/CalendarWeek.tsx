import { useState, type CSSProperties } from "react";
import { ChevronLeft, ChevronRight, ListTodo, Video } from "lucide-react";
import { useTranslation } from "../../i18n";
import type { CalendarEvent, CalendarSnapshot } from "./api";
import { resolveCalendarColor, type CalendarPrefs } from "./calendarPrefs";
import { eventCalendars } from "./dedup.ts";
import { joinCalendarMeeting } from "./joinMeeting";
import { isRead, isoWeekNumber } from "./monthView.ts";
import { SCHEDULED_TODO_UID } from "./todoEvents";
import { clockTime } from "./upcoming";
import { shiftWeek, weekDayBuckets, weekDays, weekStartOf } from "./weekView.ts";
import "./CalendarWeek.css";

export function CalendarWeek({
  weekStart,
  today,
  selected,
  now,
  events,
  snapshot,
  prefs,
  weekStartsOn,
  onShiftWeek,
  onBackToToday,
  onPickDay,
}: {
  weekStart: number;
  today: number;
  selected: number;
  now: number;
  events: readonly CalendarEvent[];
  snapshot: CalendarSnapshot;
  prefs: CalendarPrefs;
  weekStartsOn: "monday" | "sunday";
  onShiftWeek: (nextWeekStart: number) => void;
  onBackToToday: () => void;
  onPickDay: (day: number) => void;
}) {
  const text = useTranslation().calendar;
  const [unfoldedDays, setUnfoldedDays] = useState<ReadonlySet<number>>(() => new Set());
  const days = weekDays(weekStart);
  const buckets = weekDayBuckets(events, days);
  const currentWeekStart = weekStartOf(today, weekStartsOn);
  const inCurrentWeek = weekStart === currentWeekStart;
  const weekdays = weekStartsOn === "sunday" ? [text.weekdays[6], ...text.weekdays.slice(0, 6)] : text.weekdays;
  const weekNum = isoWeekNumber(days[weekStartsOn === "sunday" ? 1 : 0]);

  const toggleFold = (day: number) => {
    setUnfoldedDays((current) => {
      const next = new Set(current);
      if (next.has(day)) next.delete(day);
      else next.add(day);
      return next;
    });
  };

  const renderCard = (event: CalendarEvent) => {
    const past = event.endMs <= now;
    const running = event.startMs <= now && now < event.endMs;
    const todo = event.uid.startsWith(SCHEDULED_TODO_UID);
    const sources = todo ? [] : eventCalendars(event);
    const color = todo ? null : sources.map((name) => resolveCalendarColor(name, prefs.calendarColors, snapshot.calendarColors)).find((value): value is string => value !== null) ?? null;
    const timeText = event.allDay ? (todo ? text.todo : text.allDay) : clockTime(event.startMs);
    const fullTime = event.allDay ? timeText : `${clockTime(event.startMs)}–${clockTime(event.endMs)}`;
    const tooltip = [fullTime, event.title || text.untitled, event.location, sources.join(" · ")].filter(Boolean).join(" · ");
    const style = color ? ({ "--calendar-event-color": color } as CSSProperties) : undefined;
    return (
      <li
        key={`${event.uid}:${event.startMs}`}
        className={`calendar-week__item${event.allDay ? " calendar-week__item--allday" : ""}${past ? " calendar-week__item--past" : ""}${running && !event.allDay ? " calendar-week__item--now" : ""}${todo ? " calendar-week__item--todo" : ""}`}
        style={style}
        title={tooltip}
      >
        <span className="calendar-week__meta">
          <span className="calendar-week__time">
            {todo && <ListTodo size={10} strokeWidth={2.2} aria-hidden="true" />}
            {timeText}
          </span>
          {event.meetingLink && !past && (
            <button
              className="calendar-week__join"
              type="button"
              aria-label={text.joinLabel(event.title || text.untitled)}
              onClick={() => joinCalendarMeeting(event.meetingLink!, prefs.pauseMediaOnJoin)}
            >
              <Video size={10} strokeWidth={2.4} aria-hidden="true" />
            </button>
          )}
        </span>
        <span className="calendar-week__name">{event.title || text.untitled}</span>
      </li>
    );
  };

  return (
    <div className="calendar-week" aria-label={text.rangeWeek}>
      <div className="calendar-week__bar">
        <span className="calendar-week__title">{text.weekRange(new Date(days[0]), new Date(days[6]))}</span>
        {prefs.showWeekNumbers && <span className="calendar-week__wk">{text.weekNumber(weekNum)}</span>}
        <span className="calendar-week__spacer" />
        <div className="calendar-week__nav">
          {!inCurrentWeek && (
            <button className="calendar-week__today" type="button" onClick={onBackToToday}>
              {text.backToToday}
            </button>
          )}
          <button
            className="calendar-week__turn"
            type="button"
            aria-label={text.previousWeek}
            onClick={() => onShiftWeek(shiftWeek(weekStart, -1))}
          >
            <ChevronLeft size={14} strokeWidth={2.2} aria-hidden="true" />
          </button>
          <button
            className="calendar-week__turn"
            type="button"
            aria-label={text.nextWeek}
            onClick={() => onShiftWeek(shiftWeek(weekStart, 1))}
          >
            <ChevronRight size={14} strokeWidth={2.2} aria-hidden="true" />
          </button>
        </div>
      </div>
      <div className="calendar-week__grid" role="grid" aria-label={text.rangeWeek}>
        {buckets.map(({ day, allDay, timed, mark }, index) => {
          const date = new Date(day);
          const total = allDay.length + timed.length;
          const canFold = prefs.foldAllDay && allDay.length > 1;
          const expanded = unfoldedDays.has(day);
          const shownAllDay = canFold && !expanded ? [allDay[0]] : allDay;
          const read = snapshot.fromMs === 0 || isRead(snapshot, day);
          return (
            <div
              key={day}
              className={`calendar-week__col${day === today ? " calendar-week__col--today" : ""}${day === selected ? " calendar-week__col--selected" : ""}`}
            >
              <button
                className="calendar-week__head"
                type="button"
                aria-current={day === today ? "date" : undefined}
                aria-label={text.dayLabel(text.dayTitle(date), total)}
                onClick={() => onPickDay(day)}
              >
                <span className="calendar-week__weekday">{weekdays[index]}</span>
                <span className="calendar-week__date">{date.getDate()}</span>
                {mark && (
                  <span className={`calendar-week__mark calendar-week__mark--${mark}`} aria-hidden="true">
                    {mark === "off" ? text.off : text.work}
                  </span>
                )}
              </button>
              <div className="calendar-week__body">
                {total > 0 ? (
                  <ul className="calendar-week__list">
                    {shownAllDay.map(renderCard)}
                    {canFold && (
                      <li>
                        <button
                          className="calendar-week__more"
                          type="button"
                          aria-expanded={expanded}
                          onClick={() => toggleFold(day)}
                        >
                          {expanded ? text.foldAllDay : `+${allDay.length - 1}`}
                        </button>
                      </li>
                    )}
                    {timed.map(renderCard)}
                  </ul>
                ) : !read ? (
                  <p className="calendar-week__empty">—</p>
                ) : null}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
