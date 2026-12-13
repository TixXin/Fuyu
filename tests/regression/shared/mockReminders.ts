import { emit } from "@tauri-apps/api/event";
import type { IslandReminders, QueuedReminder, ReminderAction } from "../../../src/desktop/ui/features/timer/reminderQueue";

export function mockReminders() {
  let state: IslandReminders = { reminders: [], held: false };

  const show = (next: IslandReminders) => {
    state = next;
    return emit("island-reminders-changed", state);
  };
  const place = (reminders: readonly QueuedReminder[], reminder: QueuedReminder) =>
    reminders.some((entry) => entry.id === reminder.id)
      ? reminders.map((entry) => (entry.id === reminder.id ? reminder : entry))
      : [...reminders, reminder];

  return {
    hold: (held: boolean) => show({ ...state, held }),
    answer: async (command: string, payload: unknown): Promise<unknown> => {
      const args = (payload ?? {}) as { reminder: QueuedReminder; source: string; reminders: QueuedReminder[]; id: string; action: ReminderAction };
      switch (command) {
        case "get_island_reminders":
          return state;
        case "push_island_reminder":
          await show({ ...state, reminders: place(state.reminders, args.reminder) });
          return null;
        case "replace_island_reminders": {
          const kept = state.reminders.filter((entry) => entry.source !== args.source || args.reminders.some((wanted) => wanted.id === entry.id));
          await show({ ...state, reminders: args.reminders.reduce(place, kept) });
          return null;
        }
        case "act_on_island_reminder": {
          if (!state.reminders.some((entry) => entry.id === args.id)) return false;
          await show({ ...state, reminders: state.reminders.filter((entry) => entry.id !== args.id) });
          await emit("island-reminder-action", { id: args.id, action: args.action });
          return true;
        }
        default:
          return null;
      }
    },
  };
}
