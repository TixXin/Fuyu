import type { Reminder } from "@fuyu/plugin-services";

export type { ReminderIcon } from "@fuyu/plugin-services";

export type ReminderHandlers = {
  onComplete?: () => void;
  onSnooze?: () => void;
  onDismiss?: () => void;
};

export type IslandReminder = Reminder & ReminderHandlers;
export type ReminderAction = "complete" | "snooze" | "dismiss";
export type QueuedReminder = Reminder & { completable: boolean; ownerSnoozes: boolean };
export type IslandReminders = { reminders: readonly QueuedReminder[]; held: boolean };

export const NO_REMINDERS: IslandReminders = { reminders: [], held: false };

export function queuedReminder({ onComplete, onSnooze, onDismiss: _onDismiss, ...reminder }: IslandReminder): QueuedReminder {
  return { ...reminder, completable: onComplete !== undefined, ownerSnoozes: onSnooze !== undefined };
}

export function createReminderHandlers() {
  const kept = new Map<string, ReminderHandlers & { source: string }>();
  return {
    keep({ id, source, onComplete, onSnooze, onDismiss }: IslandReminder) {
      kept.set(id, { source, onComplete, onSnooze, onDismiss });
    },
    dropSource(source: string, wanted: readonly IslandReminder[]) {
      for (const [id, entry] of kept) {
        if (entry.source === source && !wanted.some((reminder) => reminder.id === id)) kept.delete(id);
      }
    },
    completes: (id: string) => kept.get(id)?.onComplete !== undefined,
    run(id: string, action: ReminderAction) {
      const entry = kept.get(id);
      if (!entry) return;
      if (action === "snooze") {
        entry.onSnooze?.();
        return;
      }
      kept.delete(id);
      if (action === "complete") entry.onComplete?.();
      else entry.onDismiss?.();
    },
  };
}
