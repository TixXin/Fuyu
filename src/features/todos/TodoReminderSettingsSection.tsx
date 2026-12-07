import { useId } from "react";
import { Volume2 } from "lucide-react";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsInput } from "../../components/settings/SettingsInput";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { SettingsSelect } from "../../components/settings/SettingsSelect";
import { SettingsSwitch } from "../../components/settings/SettingsSwitch";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../i18n";
import {
  TODO_DEADLINE_THRESHOLD_DAYS,
  TODO_DUE_REMINDER_SCOPES,
  TODO_REMINDER_ALERT_LEVELS,
  TODO_TIMED_THRESHOLD_MINUTES,
  parseClockTime,
  playTodoCompleteSound,
  type TodoDeadlineThresholdDays,
  type TodoDueReminderScope,
  type TodoReminderAlertLevel,
  type TodoTimedThresholdMinutes,
} from "./todoPrefs.ts";
import { useTodoPrefs } from "./useTodoPrefs";
import "./TodoReminderSettingsSection.css";

type TimedThresholdOption = `${TodoTimedThresholdMinutes}`;
type DeadlineThresholdOption = `${TodoDeadlineThresholdDays}`;

export function TodoReminderSettingsSection() {
  const t = useTranslation();
  const text = t.settings.todo;
  const [prefs, setPrefs] = useTodoPrefs();
  const soundSwitchId = useId();

  const timedApproachingOptions: readonly { value: TimedThresholdOption; label: string }[] =
    TODO_TIMED_THRESHOLD_MINUTES.map((minutes) => ({
      value: `${minutes}`,
      label: text.timedApproachingMinutes(minutes),
    }));

  const timedOverdueOptions: readonly { value: TimedThresholdOption; label: string }[] =
    TODO_TIMED_THRESHOLD_MINUTES.map((minutes) => ({
      value: `${minutes}`,
      label: text.timedOverdueMinutes(minutes),
    }));

  const deadlineApproachingOptions: readonly { value: DeadlineThresholdOption; label: string }[] =
    TODO_DEADLINE_THRESHOLD_DAYS.map((days) => ({
      value: `${days}`,
      label: text.deadlineApproachingDays(days),
    }));

  const deadlineOverdueOptions: readonly { value: DeadlineThresholdOption; label: string }[] =
    TODO_DEADLINE_THRESHOLD_DAYS.map((days) => ({
      value: `${days}`,
      label: text.deadlineOverdueDays(days),
    }));

  const alertLevelOptions: readonly { value: TodoReminderAlertLevel; label: string }[] =
    TODO_REMINDER_ALERT_LEVELS.map((level) => ({
      value: level,
      label: text.alertLevelOptions[level],
    }));

  const scopeOptions: readonly { value: TodoDueReminderScope; label: string }[] = TODO_DUE_REMINDER_SCOPES.map((scope) => ({
    value: scope,
    label: text.dueReminderScopeOptions[scope],
  }));

  return (
    <>
      <SettingsGroup title={text.reminderGroup}>
        <SettingsToggleRow
          title={text.timedReminder}
          description={text.timedReminderHint}
          checked={prefs.timedReminderEnabled}
          onChange={(timedReminderEnabled) => setPrefs((current) => ({ ...current, timedReminderEnabled }))}
        />
        {prefs.timedReminderEnabled && (
          <>
            <SettingsRow
              indent
              title={text.timedApproaching}
              control={
                <SettingsSelect
                  value={`${prefs.timedApproachingMinutes}` as TimedThresholdOption}
                  options={timedApproachingOptions}
                  ariaLabel={text.timedApproaching}
                  onChange={(value) =>
                    setPrefs((current) => ({
                      ...current,
                      timedApproachingMinutes: Number(value) as TodoTimedThresholdMinutes,
                    }))
                  }
                />
              }
            />
            <SettingsRow
              indent
              title={text.timedOverdue}
              control={
                <SettingsSelect
                  value={`${prefs.timedOverdueMinutes}` as TimedThresholdOption}
                  options={timedOverdueOptions}
                  ariaLabel={text.timedOverdue}
                  onChange={(value) =>
                    setPrefs((current) => ({
                      ...current,
                      timedOverdueMinutes: Number(value) as TodoTimedThresholdMinutes,
                    }))
                  }
                />
              }
            />
          </>
        )}
        <SettingsToggleRow
          title={text.deadlineReminder}
          description={text.deadlineReminderHint}
          checked={prefs.deadlineReminderEnabled}
          onChange={(deadlineReminderEnabled) =>
            setPrefs((current) => ({
              ...current,
              deadlineReminderEnabled,
              deadlineApproachingBanner: false,
              deadlineReminder: !deadlineReminderEnabled
                ? "off"
                : current.approachingAlertLevel === "strong"
                  ? "dayBefore"
                  : "sameDay",
            }))
          }
        />
        {prefs.deadlineReminderEnabled && (
          <>
            <SettingsRow
              indent
              title={text.deadlineApproaching}
              control={
                <SettingsSelect
                  value={`${prefs.deadlineApproachingDays}` as DeadlineThresholdOption}
                  options={deadlineApproachingOptions}
                  ariaLabel={text.deadlineApproaching}
                  onChange={(value) =>
                    setPrefs((current) => ({
                      ...current,
                      deadlineApproachingDays: Number(value) as TodoDeadlineThresholdDays,
                    }))
                  }
                />
              }
            />
            <SettingsRow
              indent
              title={text.deadlineOverdue}
              control={
                <SettingsSelect
                  value={`${prefs.deadlineOverdueDays}` as DeadlineThresholdOption}
                  options={deadlineOverdueOptions}
                  ariaLabel={text.deadlineOverdue}
                  onChange={(value) =>
                    setPrefs((current) => ({
                      ...current,
                      deadlineOverdueDays: Number(value) as TodoDeadlineThresholdDays,
                    }))
                  }
                />
              }
            />
          </>
        )}
        <SettingsRow
          title={text.dueReminderScope}
          description={text.dueReminderScopeHint}
          control={
            <SettingsSelect
              value={prefs.dueReminderScope}
              options={scopeOptions}
              ariaLabel={text.dueReminderScope}
              onChange={(dueReminderScope) => setPrefs((current) => ({ ...current, dueReminderScope }))}
            />
          }
        />
      </SettingsGroup>
      <SettingsGroup title={text.alertLevelsGroup}>
        <SettingsRow
          title={text.approachingAlert}
          description={text.approachingAlertHint}
          control={
            <SettingsSelect
              value={prefs.approachingAlertLevel}
              options={alertLevelOptions}
              ariaLabel={text.approachingAlert}
              onChange={(approachingAlertLevel) =>
                setPrefs((current) => ({
                  ...current,
                  approachingAlertLevel,
                  deadlineApproachingBanner: false,
                  deadlineReminder: !current.deadlineReminderEnabled
                    ? "off"
                    : approachingAlertLevel === "strong"
                      ? "dayBefore"
                      : "sameDay",
                }))
              }
            />
          }
        />
        <SettingsRow
          title={text.dueAlert}
          description={text.dueAlertHint}
          control={
            <SettingsSelect
              value={prefs.dueAlertLevel}
              options={alertLevelOptions}
              ariaLabel={text.dueAlert}
              onChange={(dueAlertLevel) => setPrefs((current) => ({ ...current, dueAlertLevel }))}
            />
          }
        />
        <SettingsRow
          title={text.overdueAlert}
          description={text.overdueAlertHint}
          control={
            <SettingsSelect
              value={prefs.overdueAlertLevel}
              options={alertLevelOptions}
              ariaLabel={text.overdueAlert}
              onChange={(overdueAlertLevel) => setPrefs((current) => ({ ...current, overdueAlertLevel }))}
            />
          }
        />
      </SettingsGroup>
      <SettingsGroup title={text.wrapUpGroup}>
        <SettingsToggleRow
          title={text.wrapUpReminder}
          description={text.wrapUpReminderHint}
          checked={prefs.wrapUpReminderEnabled}
          onChange={(wrapUpReminderEnabled) => setPrefs((current) => ({ ...current, wrapUpReminderEnabled }))}
        />
        {prefs.wrapUpReminderEnabled && (
          <SettingsRow
            indent
            title={text.wrapUpReminderTime}
            control={
              <SettingsInput
                type="time"
                className="todo-reminder-time"
                aria-label={text.wrapUpReminderTime}
                value={prefs.wrapUpReminderTime}
                onChange={(event) => {
                  const wrapUpReminderTime = event.currentTarget.value;
                  if (parseClockTime(wrapUpReminderTime)) setPrefs((current) => ({ ...current, wrapUpReminderTime }));
                }}
              />
            }
          />
        )}
      </SettingsGroup>
      <SettingsGroup title={text.soundGroup}>
        <SettingsRow
          title={text.completionSound}
          labelFor={soundSwitchId}
          control={
            <>
              <SettingsLinkButton onClick={playTodoCompleteSound}>
                <Volume2 size={13} strokeWidth={2.2} aria-hidden="true" />
                {t.settings.sounds.preview}
              </SettingsLinkButton>
              <SettingsSwitch
                id={soundSwitchId}
                checked={prefs.completionSound}
                onChange={(completionSound) => setPrefs((current) => ({ ...current, completionSound }))}
              />
            </>
          }
        />
      </SettingsGroup>
    </>
  );
}
