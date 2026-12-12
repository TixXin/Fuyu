import { ListTodo } from "lucide-react";
import { NoticeSourceRow } from "../../components/settings/NoticeSourceRow";
import { useTranslation } from "../../i18n";
import type { NoticeSourceProps } from "../plugin-kernel/settingsSlots";
import { useTodoPrefs } from "./useTodoPrefs";

export function TodoNoticeSource({ onShowPage }: NoticeSourceProps) {
  const text = useTranslation().settings.noticeCenter.todos;
  const [prefs] = useTodoPrefs();
  const island = [
    prefs.timedReminderEnabled ? text.timed : "",
    prefs.deadlineReminderEnabled ? text.deadline : "",
    prefs.wrapUpReminderEnabled ? text.wrapUp : "",
  ].filter(Boolean).join(" · ");
  return <NoticeSourceRow source="todos" icon={ListTodo} name={text.name} hint={text.hint} island={island} onOpen={() => onShowPage("todosReminders")} />;
}
