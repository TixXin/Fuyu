import type { ReactNode } from "react";
import { useTranslation } from "../../../i18n";
import { defineSlot } from "../../plugin-kernel/slots";
import { todoLine } from "./islandState";
import { OWNER } from "./owner.ts";
import "./CollapsedTodoAlert.css";

type LineContext = {
  showTitle: boolean;
  center: ReactNode | null;
};

const lineSlot = defineSlot<LineContext>("island.line/v1");

function TodoTitleLine({ showTitle }: LineContext) {
  const { title: todoTitle, titleKey, alertStage } = todoLine.use();
  if (!todoTitle) return null;
  return (
    <span className="island__active-task" key={titleKey ?? todoTitle} data-todo-alert={alertStage ?? undefined}>
      {showTitle ? "· " : ""}
      {alertStage && <span className="island__todo-alert-dot" aria-hidden="true" />}
      {todoTitle}
    </span>
  );
}

function TodoCountLine({ showTitle, center }: LineContext) {
  const t = useTranslation();
  const { count: todoCount, countAlertStage } = todoLine.use();
  if (todoCount === null) return null;
  return (
    <span className="island__todo-count" data-todo-alert={countAlertStage ?? undefined}>
      {showTitle ? "· " : ""}
      {center && <span className="island__todo-center">{center}</span>}
      {countAlertStage && <span className="island__todo-alert-dot" aria-hidden="true" />}
      {t.island.pendingTodos(todoCount)}
    </span>
  );
}

lineSlot.add({ id: "todos.title", component: TodoTitleLine }, OWNER);
lineSlot.add({ id: "todos.count", component: TodoCountLine }, OWNER);
