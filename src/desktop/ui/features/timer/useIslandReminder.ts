import type { QueuedReminder } from "./reminderQueue";
import { useIslandReminders } from "./reminders";

export type ShownReminder = { current: QueuedReminder; more: number };

export function useIslandReminder(): ShownReminder | null {
  const { reminders, held } = useIslandReminders();
  const current = reminders[0];
  return current && !held ? { current, more: reminders.length - 1 } : null;
}
