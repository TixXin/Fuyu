import { useState } from "react";
import { Pencil, Play, Plus, Trash2 } from "lucide-react";
import type { ActionEntry, ActionScheduleEntry } from "@fuyu/plugin-services";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsInlineConfirm } from "../../../components/settings/SettingsInlineConfirm";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsSwitch } from "../../../components/settings/SettingsSwitch";
import { useErrorText, useLocale, useTranslation } from "../../../i18n";
import { isNativeError } from "../../../i18n/nativeError";
import { ActionScheduleEditor, formatScheduleTime } from "./ActionScheduleEditor";
import { textOf } from "./draft.ts";
import { hostAway } from "./hostAway.ts";
import { useActionSchedules } from "./useActionSchedules.ts";
import "./ActionSchedules.css";

function triggerSummary(
  entry: ActionScheduleEntry,
  t: ReturnType<typeof useTranslation>["settings"]["actions"]["schedule"],
  locale: string,
): string {
  const { trigger } = entry;
  if (trigger.kind === "once") return t.summaryOnce(formatScheduleTime(trigger.runAt, locale));
  if (trigger.kind === "interval") return t.intervalEvery(trigger.everyMinutes);
  if (trigger.kind === "daily") {
    const time = `${String(trigger.hour).padStart(2, "0")}:${String(trigger.minute).padStart(2, "0")}`;
    const days =
      trigger.weekdays && trigger.weekdays.length > 0
        ? trigger.weekdays.map((day) => t.weekdays[day]).join(" ")
        : t.everyDay;
    return t.summaryDaily(days, time);
  }
  return t.summaryCron(trigger.expr);
}

export function ActionSchedulesSection({ entries, quiet }: { entries: readonly ActionEntry[]; quiet: boolean }) {
  const translation = useTranslation();
  const actions = translation.settings.actions;
  const t = actions.schedule;
  const errorText = useErrorText();
  const { locale } = useLocale();
  const lang = locale === "en" ? "en" : "zh-CN";
  const state = useActionSchedules();
  const [editing, setEditing] = useState<{ kind: "new" } | { kind: "edit"; entry: ActionScheduleEntry } | null>(null);

  const toggle = async (schedule: ActionScheduleEntry, checked: boolean) => {
    const saved = await state.toggle(schedule, checked);
    if (checked && saved && !saved.enabled) setEditing({ kind: "edit", entry: saved });
  };

  const unreadable = isNativeError(state.failure) && state.failure.code === "schedules-unreadable";
  const actionById = new Map(entries.map((entry) => [entry.id, entry]));

  return (
    <SettingsGroup
      title={t.title}
      footer={t.hint}
      action={
        entries.length > 0 && !editing ? (
          <SettingsLinkButton onClick={() => setEditing({ kind: "new" })}>
            <Plus size={13} strokeWidth={2.2} aria-hidden="true" />
            {t.add}
          </SettingsLinkButton>
        ) : undefined
      }
    >
      {state.failure && !quiet ? (
        <p className="actions-page__error" role="alert" style={{ padding: "8px 16px 0" }}>
          {hostAway(state.failure) ? actions.hostOff : unreadable ? t.unreadable : errorText(state.failure)}
        </p>
      ) : null}

      {state.schedules.length === 0 && !unreadable && !editing && !quiet ? (
        <p className="actions-page__empty">{entries.length > 0 ? t.empty : t.needActionHint}</p>
      ) : null}

      {state.schedules.map((schedule) => {
        const action = actionById.get(schedule.actionId);
        const title = action ? textOf(action.doc.title, lang) || action.id : schedule.actionId;
        const nextAt = schedule.nextRuns[0] ?? null;
        const last = schedule.lastRun;
        const lastTone = last?.state === "done" ? "low" : last?.state === "failed" ? "high" : "warn";
        return (
          <div key={schedule.id} className="action-schedules__row" data-schedule-id={schedule.id} data-enabled={schedule.enabled ? "true" : "false"}>
            <div className="action-schedules__main">
              <div className="action-schedules__text">
                <span className="action-schedules__title">{title}</span>
                <div className="action-schedules__meta">
                  <span className="actions-tag">{triggerSummary(schedule, t, locale)}</span>
                  {schedule.catchUpMissed ? <span className="actions-tag">{t.catchUpTag}</span> : null}
                  {!schedule.actionAvailable ? <span className="actions-tag actions-tag--warn">{t.actionUnavailable}</span> : null}
                  {!schedule.enabled && schedule.offBy === "missed" ? <span className="actions-tag actions-tag--warn">{t.missed}</span> : null}
                  {last ? (
                    <span className={`actions-tag actions-tag--${lastTone}`}>
                      {t.lastRun(t.states[last.state], formatScheduleTime(last.at, locale))}
                      {last.catchUp ? ` · ${t.lastRunCatchUp}` : ""}
                    </span>
                  ) : null}
                </div>
                {nextAt !== null ? (
                  <span className="action-schedules__sub">{t.nextRun(formatScheduleTime(nextAt, locale))}</span>
                ) : null}
                {last?.error ? <p className="actions-row__error">{last.code === "turned-off" ? translation.actions.error.codes["turned-off"] : last.error}</p> : null}
              </div>
              <SettingsSwitch
                id={`action-schedule-${schedule.id}`}
                checked={schedule.enabled}
                ariaLabel={t.enable(title)}
                onChange={(checked) => void toggle(schedule, checked)}
              />
            </div>

            <div className="action-schedules__buttons">
              <button
                className="actions-btn actions-btn--sm"
                type="button"
                data-action="run-schedule"
                disabled={!schedule.actionAvailable || state.runningId === schedule.id}
                onClick={() => void state.runNow(schedule.id)}
              >
                <Play size={12} strokeWidth={2.2} aria-hidden="true" />
                {state.runningId === schedule.id ? t.running : t.runNow}
              </button>
              <button
                className="actions-btn actions-btn--sm"
                type="button"
                data-action="edit-schedule"
                onClick={() => setEditing({ kind: "edit", entry: schedule })}
              >
                <Pencil size={12} strokeWidth={2} aria-hidden="true" />
                {t.edit}
              </button>
              <SettingsInlineConfirm
                confirmLabel={t.removeConfirm}
                tone="danger"
                onConfirm={() => void state.remove(schedule.id)}
              >
                <Trash2 size={12} strokeWidth={2} aria-hidden="true" />
                {t.remove}
              </SettingsInlineConfirm>
            </div>
          </div>
        );
      })}

      {editing ? (
        <ActionScheduleEditor
          key={editing.kind === "edit" ? editing.entry.id : "new"}
          entries={entries}
          initial={editing.kind === "edit" ? editing.entry : null}
          latest={editing.kind === "edit" ? (state.schedules.find((item) => item.id === editing.entry.id) ?? null) : null}
          busy={state.busy}
          onSave={state.save}
          onCancel={() => setEditing(null)}
        />
      ) : null}
    </SettingsGroup>
  );
}
