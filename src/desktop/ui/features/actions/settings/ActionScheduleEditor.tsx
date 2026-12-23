import { useId, useMemo, useState } from "react";
import type { ActionEntry, ActionScheduleEntry, ActionScheduleInput, ActionScheduleTrigger } from "@fuyu/plugin-services";
import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsInfoHint } from "../../../components/settings/SettingsInfoHint";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { SettingsSwitch } from "../../../components/settings/SettingsSwitch";
import { useLocale, useTranslation } from "../../../i18n";
import { MAX_INTERVAL_MINUTES, MIN_INTERVAL_MINUTES, enabledAfterEdit, nextOccurrences, parseCron } from "../schedule.ts";
import { textOf } from "./draft.ts";

type TriggerKind = ActionScheduleTrigger["kind"];

const INTERVAL_PRESETS = [15, 30, 60, 360] as const;
const WEEKDAY_INDICES = [1, 2, 3, 4, 5, 6, 0] as const;

function toDateTimeLocal(ms: number): string {
  const date = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

function toTimeInput(hour: number, minute: number): string {
  return `${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}`;
}

export function formatScheduleTime(ms: number, locale: string): string {
  return new Intl.DateTimeFormat(locale === "en" ? "en-US" : "zh-CN", {
    month: "2-digit",
    day: "2-digit",
    weekday: "short",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(new Date(ms));
}

export function ActionScheduleEditor({
  entries,
  initial,
  latest,
  busy,
  onSave,
  onCancel,
}: {
  entries: readonly ActionEntry[];
  initial: ActionScheduleEntry | null;
  latest: ActionScheduleEntry | null;
  busy: boolean;
  onSave: (input: ActionScheduleInput) => Promise<boolean>;
  onCancel: () => void;
}) {
  const t = useTranslation().settings.actions.schedule;
  const { locale } = useLocale();
  const lang = locale === "en" ? "en" : "zh-CN";
  const catchUpId = useId();
  const notifyId = useId();
  const [actionId, setActionId] = useState(initial?.actionId ?? entries[0]?.id ?? "");
  const [kind, setKind] = useState<TriggerKind>(initial?.trigger.kind ?? "daily");
  const [onceText, setOnceText] = useState(() =>
    initial?.trigger.kind === "once" ? toDateTimeLocal(initial.trigger.runAt) : toDateTimeLocal(Date.now() + 3_600_000),
  );
  const [intervalMinutes, setIntervalMinutes] = useState(() =>
    initial?.trigger.kind === "interval" ? String(initial.trigger.everyMinutes) : "30",
  );
  const [dailyTime, setDailyTime] = useState(() =>
    initial?.trigger.kind === "daily" ? toTimeInput(initial.trigger.hour, initial.trigger.minute) : "09:00",
  );
  const [weekdays, setWeekdays] = useState<number[]>(() =>
    initial?.trigger.kind === "daily" && initial.trigger.weekdays ? [...initial.trigger.weekdays] : [],
  );
  const [cronExpr, setCronExpr] = useState(() =>
    initial?.trigger.kind === "cron" ? initial.trigger.expr : "0 9 * * 1-5",
  );
  const [inputText, setInputText] = useState(initial?.input ?? "");
  const [catchUpMissed, setCatchUpMissed] = useState(initial?.catchUpMissed ?? false);
  const [notifyOnFailure, setNotifyOnFailure] = useState(initial?.notifyOnFailure ?? true);

  const selectedAction = entries.find((item) => item.id === actionId) ?? null;

  const built = useMemo((): { trigger: ActionScheduleTrigger | null; error: string | null } => {
    if (kind === "once") {
      const parsed = Date.parse(onceText);
      if (!Number.isFinite(parsed) || parsed <= 0) return { trigger: null, error: t.previewEmpty };
      return { trigger: { kind: "once", runAt: parsed }, error: null };
    }
    if (kind === "interval") {
      const value = Number(intervalMinutes);
      if (!Number.isInteger(value) || value < MIN_INTERVAL_MINUTES || value > MAX_INTERVAL_MINUTES) {
        return { trigger: null, error: `${MIN_INTERVAL_MINUTES}–${MAX_INTERVAL_MINUTES}` };
      }
      return { trigger: { kind: "interval", everyMinutes: value }, error: null };
    }
    if (kind === "daily") {
      const match = /^(\d{2}):(\d{2})$/.exec(dailyTime);
      if (!match) return { trigger: null, error: t.previewEmpty };
      const hour = Number(match[1]);
      const minute = Number(match[2]);
      if (hour > 23 || minute > 59) return { trigger: null, error: t.previewEmpty };
      return {
        trigger: weekdays.length > 0 ? { kind: "daily", hour, minute, weekdays: [...weekdays].sort((a, b) => a - b) } : { kind: "daily", hour, minute },
        error: null,
      };
    }
    const parsed = parseCron(cronExpr);
    if (!parsed.ok) return { trigger: null, error: parsed.error };
    return { trigger: { kind: "cron", expr: cronExpr.trim() }, error: null };
  }, [cronExpr, dailyTime, intervalMinutes, kind, onceText, t.previewEmpty, weekdays]);

  const previewRuns = useMemo(() => {
    if (!built.trigger) return [];
    return nextOccurrences(built.trigger, Date.now(), 3);
  }, [built.trigger]);

  const canSave = Boolean(actionId && built.trigger && !busy);

  const toggleWeekday = (day: number) => {
    setWeekdays((prev) => (prev.includes(day) ? prev.filter((item) => item !== day) : [...prev, day]));
  };

  const handleSubmit = async () => {
    if (!built.trigger || !actionId) return;
    const saved = await onSave({
      ...(initial ? { id: initial.id, enabled: enabledAfterEdit(latest ?? initial, built.trigger, Date.now(), initial.updatedAt) } : { enabled: true }),
      actionId,
      trigger: built.trigger,
      catchUpMissed,
      notifyOnFailure,
      ...(inputText.trim() ? { input: inputText } : {}),
    });
    if (saved) onCancel();
  };

  const actionOptions = entries.map((entry) => ({
    value: entry.id,
    label: textOf(entry.doc.title, lang) || entry.id,
  }));

  return (
    <div className="action-schedules__editor" data-schedule-editor="true">
      <p className="action-schedules__editor-title">{initial ? t.editTitle : t.newTitle}</p>

      <div className="action-schedules__field">
        <span className="action-schedules__label">{t.actionLabel}</span>
        <SettingsSelect
          value={actionId}
          ariaLabel={t.actionLabel}
          options={actionOptions}
          onChange={setActionId}
        />
      </div>

      {selectedAction?.summary.input === "text" ? (
        <label className="action-schedules__field">
          <span className="action-schedules__label">{t.inputLabel}</span>
          <input
            className="action-schedules__input"
            type="text"
            value={inputText}
            placeholder={t.inputPlaceholder}
            onChange={(event) => setInputText(event.target.value)}
          />
        </label>
      ) : null}

      <div className="action-schedules__field">
        <span className="action-schedules__label">{t.kindLabel}</span>
        <SettingsChoice
          value={kind}
          ariaLabel={t.kindLabel}
          options={[
            { value: "once", label: t.kinds.once },
            { value: "interval", label: t.kinds.interval },
            { value: "daily", label: t.kinds.daily },
            { value: "cron", label: t.kinds.cron },
          ]}
          onChange={setKind}
        />
      </div>

      {kind === "once" ? (
        <label className="action-schedules__field">
          <span className="action-schedules__label">{t.onceLabel}</span>
          <input
            className="action-schedules__input action-schedules__input--mono"
            type="datetime-local"
            value={onceText}
            onChange={(event) => setOnceText(event.target.value)}
          />
        </label>
      ) : null}

      {kind === "interval" ? (
        <div className="action-schedules__field">
          <span className="action-schedules__label">{t.intervalLabel}</span>
          <div className="action-schedules__inline">
            <input
              className="action-schedules__input action-schedules__input--number action-schedules__input--mono"
              type="number"
              min={MIN_INTERVAL_MINUTES}
              max={MAX_INTERVAL_MINUTES}
              value={intervalMinutes}
              aria-label={t.intervalLabel}
              onChange={(event) => setIntervalMinutes(event.target.value)}
            />
            <span className="action-schedules__unit">{t.intervalUnit}</span>
          </div>
          <div className="action-schedules__chips">
            {INTERVAL_PRESETS.map((minutes) => (
              <button
                key={minutes}
                type="button"
                className="action-schedules__chip"
                aria-pressed={intervalMinutes === String(minutes)}
                onClick={() => setIntervalMinutes(String(minutes))}
              >
                {t.intervalEvery(minutes)}
              </button>
            ))}
          </div>
        </div>
      ) : null}

      {kind === "daily" ? (
        <>
          <label className="action-schedules__field">
            <span className="action-schedules__label">{t.dailyTimeLabel}</span>
            <input
              className="action-schedules__input action-schedules__input--mono"
              type="time"
              value={dailyTime}
              onChange={(event) => setDailyTime(event.target.value)}
            />
          </label>
          <div className="action-schedules__field">
            <span className="action-schedules__label action-schedules__label--hinted">
              {t.weekdaysLabel}
              <SettingsInfoHint content={t.weekdaysHint} />
            </span>
            <div className="action-schedules__chips">
              {WEEKDAY_INDICES.map((day) => (
                <button
                  key={day}
                  type="button"
                  className="action-schedules__chip"
                  data-weekday={day}
                  aria-pressed={weekdays.includes(day)}
                  onClick={() => toggleWeekday(day)}
                >
                  {t.weekdays[day]}
                </button>
              ))}
            </div>
          </div>
        </>
      ) : null}

      {kind === "cron" ? (
        <div className="action-schedules__field">
          <label className="action-schedules__field">
            <span className="action-schedules__label">{t.cronLabel}</span>
            <input
              className="action-schedules__input action-schedules__input--mono"
              type="text"
              value={cronExpr}
              placeholder={t.cronPlaceholder}
              data-schedule-cron="true"
              onChange={(event) => setCronExpr(event.target.value)}
            />
          </label>
          <div className="action-schedules__chips">
            <button type="button" className="action-schedules__chip" onClick={() => setCronExpr("0 * * * *")}>
              {t.cronPresets.hourly}
            </button>
            <button type="button" className="action-schedules__chip" onClick={() => setCronExpr("0 9 * * 1-5")}>
              {t.cronPresets.weekdayMorning}
            </button>
            <button type="button" className="action-schedules__chip" onClick={() => setCronExpr("30 18 * * *")}>
              {t.cronPresets.dailyEvening}
            </button>
          </div>
          {built.error ? <p className="actions-page__error" role="alert">{built.error}</p> : null}
        </div>
      ) : null}

      <div className="action-schedules__preview" data-schedule-preview="true">
        <span className="action-schedules__preview-title">{t.previewTitle}</span>
        {previewRuns.length > 0 ? (
          <ol className="action-schedules__preview-list">
            {previewRuns.map((at) => (
              <li key={at}>{formatScheduleTime(at, locale)}</li>
            ))}
          </ol>
        ) : (
          <span className="action-schedules__empty">{t.previewEmpty}</span>
        )}
      </div>

      <div className="action-schedules__toggles">
        <div className="action-schedules__toggle">
          <div className="action-schedules__toggle-text">
            <span className="action-schedules__label action-schedules__label--hinted">
              {t.catchUpLabel}
              <SettingsInfoHint content={t.catchUpHint} />
            </span>
          </div>
          <SettingsSwitch id={catchUpId} checked={catchUpMissed} ariaLabel={t.catchUpLabel} onChange={setCatchUpMissed} />
        </div>
        <div className="action-schedules__toggle">
          <div className="action-schedules__toggle-text">
            <span className="action-schedules__label action-schedules__label--hinted">
              {t.notifyFailureLabel}
              <SettingsInfoHint content={t.notifyFailureHint} />
            </span>
          </div>
          <SettingsSwitch id={notifyId} checked={notifyOnFailure} ariaLabel={t.notifyFailureLabel} onChange={setNotifyOnFailure} />
        </div>
      </div>

      <div className="action-schedules__footer">
        <button className="actions-btn actions-btn--primary" type="button" data-action="save-schedule" disabled={!canSave} onClick={() => void handleSubmit()}>
          {t.save}
        </button>
        <button className="actions-btn actions-btn--ghost" type="button" data-action="cancel-schedule" onClick={onCancel}>
          {t.cancel}
        </button>
      </div>
    </div>
  );
}
