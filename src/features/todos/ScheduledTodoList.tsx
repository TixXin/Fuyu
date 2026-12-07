import { Trash2 } from "lucide-react";
import { useTranslation } from "../../i18n";
import { getLocalDateString } from "../../utils/date";
import { formatDeadlineBadge } from "./deadline.ts";
import { TodoNoteImages } from "./island/TodoNoteImages";
import { TodoTagMenu } from "./island/TodoTagMenu";
import { noteImagePaths, stripNoteImages } from "./noteImages.ts";
import type { TodoTags } from "./tags";
import type { ScheduledTodo } from "./types";
import { useTodoPrefs } from "./useTodoPrefs";
import "./ScheduledTodoList.css";

export function ScheduledTodoList({
  todos,
  onDelete,
  onTag,
}: {
  todos: ScheduledTodo[];
  onDelete: (id: string) => void;
  onTag: (id: string, tags: TodoTags) => void;
}) {
  const t = useTranslation();
  const [prefs] = useTodoPrefs();
  const approachingDays =
    prefs.deadlineReminderEnabled && prefs.approachingAlertLevel !== "off" ? prefs.deadlineApproachingDays : 0;

  if (todos.length === 0) {
    return <div className="todo-empty">{t.notebook.noScheduled}</div>;
  }

  const today = getLocalDateString();
  const format = new Intl.DateTimeFormat(t.localeTag, { month: "long", day: "numeric", weekday: "short" });
  const groups = new Map<string, ScheduledTodo[]>();
  for (const todo of todos) {
    groups.set(todo.date, [...(groups.get(todo.date) ?? []), todo]);
  }

  return (
    <div className="todo-list scheduled-list" role="list">
      {[...groups].map(([date, items]) => {
        const label = format.format(new Date(`${date}T00:00:00`));
        return (
          <div key={date} className="scheduled-list__group" role="group" aria-label={label}>
            <div className="scheduled-list__date">{label}</div>
            {items.map((todo) => {
              const deadlineBadge = formatDeadlineBadge(todo.deadline, today, t.localeTag, t.todoIsland.tags, approachingDays);
              const cleanNote = stripNoteImages(todo.note);
              const hasImages = noteImagePaths(todo.note).length > 0;
              return (
                <div key={todo.id} className="scheduled-list__item" role="listitem">
                  <span>{todo.project && <span className="todo-project-tag">{todo.project}</span>}{todo.title}</span>
                  {deadlineBadge && (
                    <span className="todo-island-row__tail-badge todo-island-row__deadline" data-tone={deadlineBadge.tone} title={todo.deadline}>
                      {deadlineBadge.label}
                    </span>
                  )}
                  <TodoTagMenu todo={todo} today={today} onTag={(tags) => onTag(todo.id, tags)} />
                  <button
                    type="button"
                    aria-label={t.notebook.deleteScheduled(todo.title)}
                    onClick={() => onDelete(todo.id)}
                  >
                    <Trash2 size={13} strokeWidth={2.2} />
                  </button>
                  {(cleanNote || hasImages) && (
                    <div className="scheduled-list__details">
                      {cleanNote && <div className="scheduled-list__note">{cleanNote}</div>}
                      {hasImages && <TodoNoteImages text={todo.note} />}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        );
      })}
    </div>
  );
}
