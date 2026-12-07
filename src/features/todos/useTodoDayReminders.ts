import { useTranslation } from "../../i18n";
import type { TodoGameQuietSettings } from "./gameQuiet.ts";
import type { TodoPrefs } from "./todoPrefs.ts";
import type { TodoItem } from "./types.ts";
import { useTodoStagedReminders } from "./useTodoStagedReminders";
import { useTodoWrapUpReminder } from "./useTodoWrapUpReminder";

export function useTodoDayReminders(
  prefs: TodoPrefs,
  date: string,
  todos: readonly TodoItem[],
  onCompleteTodo?: (todoId: string) => void,
  { enabled = true, gameQuiet }: { enabled?: boolean; gameQuiet?: TodoGameQuietSettings } = {},
) {
  const text = useTranslation().todoIsland.reminders;
  useTodoStagedReminders({
    enabled,
    prefs,
    date,
    todos,
    text,
    gameQuiet,
    onCompleteTodo,
  });
  useTodoWrapUpReminder({
    enabled: enabled && prefs.wrapUpReminderEnabled,
    time: prefs.wrapUpReminderTime,
    date,
    dayStartHour: prefs.dayStartHour,
    todos,
    title: text.wrapUp,
  });
}
