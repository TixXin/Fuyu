import { useState } from "react";
import { ChevronDown, ChevronLeft, ChevronRight } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { lunarParts } from "../../../utils/lunar";
import { normalizeTodoTime } from "../leadingTime";
import { LUNAR_MONTH_MAX_DAY, SOLAR_MONTH_MAX_DAYS } from "../recurrence";
import type { TodoRecurrence } from "../types";
import "./TodoTimePanel.css";

const FULL_TIME_SLOTS = ["08:00", "09:00", "12:00", "14:00", "18:00", "20:00", "21:00"] as const;
const COMPACT_TIME_SLOTS = ["09:00", "14:00", "18:00"] as const;
const ISO_WEEKDAYS = [1, 2, 3, 4, 5, 6, 7] as const;
const MONTHS = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12] as const;

function defaultMonthFor(recurrence: TodoRecurrence, today: string): number {
  if (recurrence.month !== undefined) return recurrence.month;
  if (recurrence.kind === "lunarYearly") {
    return lunarParts(new Date(`${today}T00:00:00`))?.month ?? 1;
  }
  const parsed = Number(today.slice(5, 7));
  return Number.isInteger(parsed) && parsed >= 1 && parsed <= 12 ? parsed : 1;
}

function OptionalTimeSection({
  bordered,
  slots,
  timeDraft,
  pickedTime,
  timeValid,
  label,
  noTimeLabel,
  setLabel,
  onTimeDraftChange,
  onSubmit,
}: {
  bordered: boolean;
  slots: readonly string[];
  timeDraft: string;
  pickedTime: string | null | undefined;
  timeValid: boolean;
  label: string;
  noTimeLabel: string;
  setLabel: string;
  onTimeDraftChange: (next: string) => void;
  onSubmit: () => void;
}) {
  const trimmed = timeDraft.trim();
  return (
    <div className={bordered ? "todo-recurrence-panel__time todo-recurrence-panel__time--bordered" : "todo-recurrence-panel__time"}>
      <div className="todo-time-panel__quick" role="group" aria-label={label}>
        <button
          type="button"
          className="todo-recurrence-panel__time-chip"
          data-time-slot="none"
          aria-pressed={pickedTime === undefined && trimmed === ""}
          onClick={() => onTimeDraftChange("")}
        >
          {noTimeLabel}
        </button>
        {slots.map((slot) => (
          <button
            key={slot}
            type="button"
            className="todo-recurrence-panel__time-chip"
            data-time-slot={slot}
            aria-pressed={pickedTime === slot}
            onClick={() => onTimeDraftChange(normalizeTodoTime(timeDraft) === slot ? "" : slot)}
          >
            {slot}
          </button>
        ))}
      </div>
      <form
        className="todo-time-panel__custom"
        onSubmit={(event) => {
          event.preventDefault();
          onSubmit();
        }}
      >
        <input type="time" aria-label={label} value={timeDraft} onChange={(event) => onTimeDraftChange(event.currentTarget.value)} />
        <button type="submit" className="todo-time-panel__set" disabled={!timeValid}>
          {setLabel}
        </button>
      </form>
    </div>
  );
}

type ScheduleDraft = { weekdays: number[]; month: number; monthDay: number | undefined; timeDraft: string };
type ScheduleTags = { recurrence: TodoRecurrence; time?: string };

function pickedTimeOf(timeDraft: string): string | null | undefined {
  const trimmed = timeDraft.trim();
  return trimmed === "" ? undefined : normalizeTodoTime(trimmed);
}

function maxDaysFor(kind: TodoRecurrence["kind"], month: number): number {
  if (kind === "monthly") return 31;
  return kind === "lunarYearly" ? LUNAR_MONTH_MAX_DAY : SOLAR_MONTH_MAX_DAYS[month - 1];
}

function draftRecurrence(base: TodoRecurrence, draft: ScheduleDraft): TodoRecurrence {
  const { kind } = base;
  const next: TodoRecurrence = {
    kind,
    ...(base.interval && base.interval > 1 ? { interval: base.interval } : {}),
    ...(base.remaining !== undefined ? { remaining: base.remaining } : {}),
  };
  if (kind === "weekly" && draft.weekdays.length > 0) next.weekdays = draft.weekdays;
  else if (kind === "monthly" && draft.monthDay !== undefined) next.monthDay = draft.monthDay;
  else if ((kind === "yearly" || kind === "lunarYearly") && draft.monthDay !== undefined) {
    next.month = draft.month;
    next.monthDay = Math.min(draft.monthDay, maxDaysFor(kind, draft.month));
  }
  return next;
}

export function TodoRecurrencePanel({
  recurrence,
  time,
  today,
  onDraft,
  onPick,
}: {
  recurrence: TodoRecurrence;
  time?: string;
  today: string;
  onDraft: (tags: ScheduleTags) => void;
  onPick: (tags: ScheduleTags) => void;
}) {
  const t = useTranslation();
  const text = t.todoIsland.tags;
  const nav = t.notebook;
  const { kind } = recurrence;
  const isYearly = kind === "yearly" || kind === "lunarYearly";
  const isLunar = kind === "lunarYearly";
  const hasDayGrid = kind === "monthly" || isYearly;

  const [draft, setDraft] = useState<ScheduleDraft>(() => ({
    weekdays: recurrence.weekdays ?? [],
    month: defaultMonthFor(recurrence, today),
    monthDay: recurrence.monthDay,
    timeDraft: time ?? "",
  }));
  const [pickingMonth, setPickingMonth] = useState(false);
  const { weekdays, month, monthDay, timeDraft } = draft;

  const pickedTime = pickedTimeOf(timeDraft);
  const timeValid = pickedTime !== null;
  const maxDays = maxDaysFor(kind, month);
  const monthNames = isLunar ? text.lunarMonths : text.monthsShort;

  const update = (patch: Partial<ScheduleDraft>) => {
    const next = { ...draft, ...patch };
    setDraft(next);
    const picked = pickedTimeOf(next.timeDraft);
    onDraft({ recurrence: draftRecurrence(recurrence, next), ...(picked !== null ? { time: picked } : {}) });
  };

  const changeMonth = (nextMonth: number) => {
    const limit = SOLAR_MONTH_MAX_DAYS[nextMonth - 1];
    update({ month: nextMonth, ...(!isLunar && monthDay !== undefined && monthDay > limit ? { monthDay: limit } : {}) });
  };

  const toggleWeekday = (day: number) => {
    update({ weekdays: weekdays.includes(day) ? weekdays.filter((item) => item !== day) : [...weekdays, day].sort((a, b) => a - b) });
  };

  const submit = () => {
    if (pickedTime === null) return;
    onPick({ recurrence: draftRecurrence(recurrence, draft), time: pickedTime });
  };

  return (
    <div className="todo-time-panel todo-recurrence-panel" data-recurrence-kind={kind}>
      {kind === "weekly" && (
        <div className="todo-recurrence-panel__weekdays" role="group" aria-label={text.recurrence.weekly}>
          {ISO_WEEKDAYS.map((day) => (
            <button
              key={day}
              type="button"
              className="todo-time-panel__chip todo-recurrence-panel__weekday"
              data-weekday={day}
              aria-label={text.weekdaysLabel[day - 1]}
              aria-pressed={weekdays.includes(day)}
              onClick={() => toggleWeekday(day)}
            >
              {text.weekdaysShort[day - 1]}
            </button>
          ))}
        </div>
      )}
      {isYearly && (
        <div className="todo-recurrence-panel__month-bar">
          <button type="button" className="todo-recurrence-panel__month-toggle" aria-expanded={pickingMonth} onClick={() => setPickingMonth((open) => !open)}>
            <span>{monthNames[month - 1]}</span>
            <ChevronDown size={13} strokeWidth={2.2} aria-hidden="true" />
          </button>
          <button type="button" className="todo-date-calendar__nav" aria-label={nav.previousMonth} onClick={() => changeMonth(((month + 10) % 12) + 1)}>
            <ChevronLeft size={14} strokeWidth={2.2} aria-hidden="true" />
          </button>
          <button type="button" className="todo-date-calendar__nav" aria-label={nav.nextMonth} onClick={() => changeMonth((month % 12) + 1)}>
            <ChevronRight size={14} strokeWidth={2.2} aria-hidden="true" />
          </button>
        </div>
      )}
      {isYearly && pickingMonth ? (
        <div className="todo-recurrence-panel__months" role="group" aria-label={monthNames[month - 1]}>
          {MONTHS.map((candidate) => (
            <button
              key={candidate}
              type="button"
              className="todo-recurrence-panel__day"
              data-month={candidate}
              aria-pressed={candidate === month}
              onClick={() => {
                changeMonth(candidate);
                setPickingMonth(false);
              }}
            >
              {monthNames[candidate - 1]}
            </button>
          ))}
        </div>
      ) : hasDayGrid ? (
        <div
          className={isLunar ? "todo-recurrence-panel__days todo-recurrence-panel__days--lunar" : "todo-recurrence-panel__days"}
          role="group"
          aria-label={isYearly ? monthNames[month - 1] : text.recurrence.monthly}
        >
          {Array.from({ length: maxDays }, (_, index) => index + 1).map((day) => {
            const label = isLunar ? text.lunarDayLabel(day) : String(day);
            const aria = isLunar ? `${monthNames[month - 1]} ${label}` : text.monthDayLabel(day);
            return (
              <button
                key={day}
                type="button"
                className="todo-recurrence-panel__day"
                data-month-day={day}
                aria-label={aria}
                aria-pressed={day === monthDay}
                onClick={() => update({ monthDay: monthDay === day ? undefined : day })}
              >
                {label}
              </button>
            );
          })}
        </div>
      ) : null}
      <OptionalTimeSection
        bordered={hasDayGrid}
        slots={hasDayGrid ? COMPACT_TIME_SLOTS : FULL_TIME_SLOTS}
        timeDraft={timeDraft}
        pickedTime={pickedTime}
        timeValid={timeValid}
        label={text.scheduleOptionalTimeLabel}
        noTimeLabel={text.noTimeChip}
        setLabel={text.setTime}
        onTimeDraftChange={(next) => update({ timeDraft: next })}
        onSubmit={submit}
      />
    </div>
  );
}
