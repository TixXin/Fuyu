import { effectiveDate, isValidDateKey, type CalendarKind } from "./days.ts";
import { WEEK_ORDER, cleanWeekdays, type RepeatMode, type RepeatRule } from "./repeat.ts";
import { Segmented } from "./segmented.tsx";
import { text } from "./text.ts";

const RULE_MODES = ["month", "week"] as const;

const modes = () =>
  [
    ["none", text.repeatNone],
    ["year", text.repeatYear],
    ["month", text.repeatMonth],
    ["week", text.repeatWeek],
  ] as const;

export function ruleOf(mode: RepeatMode, weekdays: readonly number[]): RepeatRule | null {
  if (mode === "month") return { every: "month" };
  return mode === "week" && weekdays.length > 0 ? { every: "week", weekdays: [...weekdays] } : null;
}

function hintFor(mode: RepeatMode, weekdays: readonly number[], date: string, calendar: CalendarKind): string {
  if (calendar === "lunar") return text.repeatSolarOnly;
  if (mode === "week" && weekdays.length === 0) return text.weekdaysNeeded;
  const rule = ruleOf(mode, weekdays);
  if (!rule || !isValidDateKey(date)) return "";
  const next = effectiveDate({ date, repeatRule: rule }, Date.now());
  if (rule.every === "week") return text.weeklyHint(next);
  const day = Number(date.slice(8));
  return day > 28 ? text.monthEndHint(day, next) : text.monthlyHint(day, next);
}

export function RepeatPicker({
  mode,
  weekdays,
  date,
  calendar,
  disabled,
  onMode,
  onWeekdays,
}: {
  mode: RepeatMode;
  weekdays: readonly number[];
  date: string;
  calendar: CalendarKind;
  disabled?: boolean;
  onMode: (mode: RepeatMode) => void;
  onWeekdays: (weekdays: number[]) => void;
}) {
  const hint = hintFor(mode, weekdays, date, calendar);
  const toggle = (day: number) => onWeekdays(cleanWeekdays(weekdays.includes(day) ? weekdays.filter((other) => other !== day) : [...weekdays, day]));
  return (
    <>
      <div className="fuyu-countdown-set__line">
        <span className="fuyu-countdown-set__label">{text.repeat}</span>
        <Segmented
          label={text.repeat}
          value={mode}
          options={modes()}
          onChange={onMode}
          disabled={disabled}
          unavailable={calendar === "lunar" ? { options: RULE_MODES, reason: text.repeatSolarOnly } : undefined}
        />
        {mode === "week" && (
          <div className="fuyu-countdown-set__weekdays" role="group" aria-label={text.weekdays}>
            {WEEK_ORDER.map((day) => (
              <button
                key={day}
                type="button"
                aria-pressed={weekdays.includes(day)}
                aria-label={text.weekdayNames[day]}
                disabled={disabled}
                className={weekdays.includes(day) ? "fuyu-countdown-set__weekday is-on" : "fuyu-countdown-set__weekday"}
                onClick={() => toggle(day)}
              >
                {text.weekdayChips[day]}
              </button>
            ))}
          </div>
        )}
      </div>
      {hint && <p className="fuyu-countdown-set__hint">{hint}</p>}
    </>
  );
}
