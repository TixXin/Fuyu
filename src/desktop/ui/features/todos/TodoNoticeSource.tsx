import { ListTodo } from "lucide-react";
import { NoticeSourceRow } from "../../components/settings/NoticeSourceRow";
import { useTranslation } from "../../i18n";
import type { NoticeSourceProps } from "../plugin-kernel/settingsSlots";
import { recallNoticeSource, rememberNoticeSource } from "../../lib/notice-pause/storage";
import { useTodoPrefs } from "./useTodoPrefs";

const ON = { timedReminderEnabled: true, deadlineReminderEnabled: true, wrapUpReminderEnabled: false };

export function TodoNoticeSource({ onShowPage }: NoticeSourceProps) {
  const text = useTranslation().settings.noticeCenter.todos;
  const [prefs, setPrefs] = useTodoPrefs();
  const island = [
    prefs.timedReminderEnabled ? text.timed : "",
    prefs.deadlineReminderEnabled ? text.deadline : "",
    prefs.wrapUpReminderEnabled ? text.wrapUp : "",
  ].filter(Boolean).join(" · ");
  const switchAll = (on: boolean) => setPrefs((current) => {
    if (on) return { ...current, ...recallNoticeSource("todos", ON) };
    const { timedReminderEnabled, deadlineReminderEnabled, wrapUpReminderEnabled } = current;
    rememberNoticeSource("todos", { timedReminderEnabled, deadlineReminderEnabled, wrapUpReminderEnabled });
    return { ...current, timedReminderEnabled: false, deadlineReminderEnabled: false, wrapUpReminderEnabled: false };
  });
  return (
    <NoticeSourceRow
      source="todos"
      icon={ListTodo}
      name={text.name}
      hint={text.hint}
      island={island}
      islandSwitch={{ id: "notice-source-todos-island", checked: island !== "", onChange: switchAll }}
      onOpen={() => onShowPage("todosReminders")}
    />
  );
}
