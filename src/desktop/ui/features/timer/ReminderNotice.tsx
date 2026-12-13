import { AlarmClockPlus, Check, X } from "lucide-react";
import { useTranslation } from "../../i18n";
import { REMINDER_ICONS } from "./reminderIcons";
import { actOnIslandReminder, canCompleteReminder } from "./reminders";
import type { ShownReminder } from "./useIslandReminder";
import "../../components/notice/IslandNotice.css";

export function ReminderNotice({ reminder }: { reminder: ShownReminder }) {
  const t = useTranslation().timer.breaks;
  const { current, more } = reminder;
  const Icon = REMINDER_ICONS[current.icon];
  const text = [current.title, current.detail, more > 0 ? t.more(more) : null].filter(Boolean).join(" · ");
  return (
    <span className="screenshot-notice reminder-notice" role="alert" title={text}>
      <Icon size={14} strokeWidth={2.2} aria-hidden="true" />
      <span className="screenshot-notice__text">{text}</span>
    </span>
  );
}

export function ReminderNoticeActions({ reminder }: { reminder: ShownReminder }) {
  const t = useTranslation().timer.breaks;
  const { id, snoozable, completable } = reminder.current;
  const stop = (run: () => void) => (event: { stopPropagation: () => void }) => {
    event.stopPropagation();
    run();
  };
  return (
    <span className="screenshot-notice__actions">
      {completable && canCompleteReminder(id) ? (
        <button className="screenshot-notice__action" type="button" aria-label={t.complete} title={t.complete} onClick={stop(() => actOnIslandReminder(id, "complete"))}>
          <Check size={13} strokeWidth={2} aria-hidden="true" />
        </button>
      ) : null}
      {snoozable !== false ? (
        <button className="screenshot-notice__action" type="button" aria-label={t.snooze} title={t.snooze} onClick={stop(() => actOnIslandReminder(id, "snooze"))}>
          <AlarmClockPlus size={13} strokeWidth={2} aria-hidden="true" />
        </button>
      ) : null}
      <button className="screenshot-notice__action" type="button" aria-label={t.skip} title={t.skip} onClick={stop(() => actOnIslandReminder(id, "dismiss"))}>
        <X size={13} strokeWidth={2} aria-hidden="true" />
      </button>
    </span>
  );
}
