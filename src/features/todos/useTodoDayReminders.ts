import { useTranslation } from "../../i18n";
import type { TodoPrefs } from "./todoPrefs.ts";
import type { TodoItem } from "./types.ts";
import { useTodoStagedReminders } from "./useTodoStagedReminders";
import { useTodoWrapUpReminder } from "./useTodoWrapUpReminder";

export function useTodoDayReminders(
  prefs: TodoPrefs,
  date: string,
  todos: readonly TodoItem[],
  onCompleteTodo?: (todoId: string) => void,
  gameDoNotDisturb = false,
) {
  const text = useTranslation().todoIsland.reminders;
  useTodoStagedReminders({
    prefs,
    date,
    todos,
    text,
    gameDoNotDisturb,
    onCompleteTodo,
  });
  useTodoWrapUpReminder({
    enabled: prefs.wrapUpReminderEnabled,
    time: prefs.wrapUpReminderTime,
    date,
    todos,
    title: text.wrapUp,
  });
}
