import { useState, type KeyboardEvent } from "react";
import { Check, Image, ListTodo, LoaderCircle, Plus, X } from "lucide-react";
import { clickOnly } from "../../../components/island-widget/clickOnly";
import { WidgetEmpty, WidgetFrame } from "../../../components/island-widget/WidgetFrame";
import { WidgetOpenButton } from "../../../components/island-widget/WidgetOpenButton";
import { useTranslation } from "../../../i18n";
import { runIslandAction } from "../../plugin-kernel/useIslandContributions";
import { defineSlot, type IslandWidgetMeta, type IslandWidgetProps } from "../../plugin-kernel/slots";
import { resolveTodoAlertState } from "../stagedReminders.ts";
import type { TodoItem } from "../types";
import { useTodoAlertNow } from "../useTodoAlertClock";
import { useTodoComposerImages } from "../useTodoImageUpload";
import { useTodoPrefs } from "../useTodoPrefs";
import { todosIsland } from "./islandState";
import { OPEN_TODOS_ACTION, TODOS_WIDGET } from "./widgets.ts";
import "./widget.css";
import { isImeKey } from "../../../lib/imeKey";

const ROW_PX = 24;
const HEAD_PX = 22;
const EMPTY_TODOS: readonly TodoItem[] = [];

const widgetSlot = defineSlot<IslandWidgetProps, IslandWidgetMeta>("island.widget/v1");

const openTodos = () => void runIslandAction(OPEN_TODOS_ACTION);

function TodosWidget({ height }: IslandWidgetProps) {
  const text = useTranslation();
  const t = text.islandWidgets;
  const island = todosIsland.use();
  const props = island?.notebookProps;
  const todos = props?.todos ?? EMPTY_TODOS;
  const currentDate = props?.currentDate ?? "";
  const [prefs] = useTodoPrefs();
  const { nowMs, includeTimed } = useTodoAlertNow(todos, currentDate, prefs, "boundary");
  const [adding, setAdding] = useState(false);
  const [draft, setDraft] = useState("");
  const composer = useTodoComposerImages({
    draft,
    fallbackPrefix: text.todoIsland.imageTaskFallback,
    onDraftChange: setDraft,
  });
  const { draftImages, upload } = composer;
  const hasMedia = adding && (draftImages.length > 0 || upload.reading || Boolean(upload.error));
  const left = todos.filter((todo) => !todo.completed);
  const rows = Math.max(adding ? 0 : 1, Math.floor((height - HEAD_PX) / ROW_PX) - (adding ? 1 : 0) - (hasMedia ? 1 : 0));
  const shown = [...left, ...todos.filter((todo) => todo.completed)].slice(0, rows);
  const close = () => {
    composer.clearImages(true);
    upload.clearError();
    setAdding(false);
    setDraft("");
  };
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    event.stopPropagation();
    if (event.key === "Escape") {
      event.preventDefault();
      close();
      return;
    }
    if (event.key !== "Enter" || isImeKey(event) || upload.reading || !island || !props) return;
    event.preventDefault();
    const added = composer.consumeSubmission(text.todoIsland.imageLabel, (submission) =>
      island.addTodoOn(submission.title, props.currentDate, submission.note),
    );
    if (added) setDraft("");
  };
  const aside = (
    <>
      {todos.length > 0 ? t.content.todosLeft(left.length) : null}
      <button className="island-widget-open todo-widget__add" data-open-island-page="todo" type="button" aria-label={text.todoIsland.widgetAdd} title={text.todoIsland.widgetAdd} aria-pressed={adding} onClick={clickOnly(() => (adding ? close() : setAdding(true)))}>
        <Plus size={12} strokeWidth={2.4} aria-hidden="true" />
      </button>
      <WidgetOpenButton label={text.todoIsland.widgetOpen} onOpen={openTodos} />
    </>
  );
  return (
    <WidgetFrame icon={ListTodo} title={t.widgets.todos} aside={aside}>
      {adding ? (
        <input
          className="todo-widget__input"
          autoFocus
          value={draft}
          placeholder={text.todoIsland.addPlaceholder}
          aria-label={text.todoIsland.widgetAdd}
          onChange={(event) => setDraft(event.target.value)}
          onPaste={upload.handlePaste}
          onKeyDown={onKeyDown}
          onClick={(event) => event.stopPropagation()}
          onBlur={() => {
            if (!draft.trim() && !composer.hasImages() && !upload.reading && !upload.error) close();
          }}
        />
      ) : null}
      {hasMedia ? (
        <div className="todo-widget__media" onClick={(event) => event.stopPropagation()}>
          {draftImages.length > 0 ? (
            <span className="todo-widget__chip">
              {draftImages[0]?.thumbnail ? (
                <img className="todo-widget__thumb" src={draftImages[0].thumbnail} alt="" draggable={false} />
              ) : (
                <Image size={11} strokeWidth={2} aria-hidden="true" />
              )}
              <span className="todo-widget__chip-label">{text.todoIsland.hasImages(draftImages.length)}</span>
              <button
                className="todo-widget__chip-clear"
                type="button"
                aria-label={text.todoIsland.removeNoteImage}
                title={text.todoIsland.removeNoteImage}
                onMouseDown={(event) => event.preventDefault()}
                onClick={clickOnly(() => composer.clearImages(true))}
              >
                <X size={10} strokeWidth={2.4} aria-hidden="true" />
              </button>
            </span>
          ) : null}
          {upload.reading ? (
            <span className="todo-widget__status" role="status">
              <LoaderCircle className="todo-widget__spin" size={11} strokeWidth={2.2} aria-hidden="true" />
              <span>{text.todoIsland.readingImageText}</span>
            </span>
          ) : null}
          {upload.error ? (
            <span className="todo-widget__error" role="alert" title={upload.error}>
              {upload.error}
            </span>
          ) : null}
        </div>
      ) : null}
      {shown.length === 0 ? (
        adding ? null : <WidgetEmpty>{t.content.todosEmpty}</WidgetEmpty>
      ) : (
        <ul className="island-widget__list">
          {shown.map((todo) => {
            const alert = resolveTodoAlertState(todo, { today: currentDate, nowMs, prefs, includeTimed });
            return (
              <li key={todo.id} className="todo-widget__row" data-done={todo.completed || undefined} data-alert={alert?.stage}>
                <button
                  className="todo-widget__check"
                  type="button"
                  role="checkbox"
                  aria-checked={todo.completed}
                  aria-label={todo.title}
                  onClick={clickOnly(() => props?.onToggleTodo(todo.id))}
                >
                  {todo.completed ? <Check size={10} strokeWidth={3} /> : null}
                </button>
                <button className="todo-widget__title" type="button" title={text.todoIsland.widgetOpen} onClick={clickOnly(openTodos)}>
                  {todo.title}
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </WidgetFrame>
  );
}

widgetSlot.add({ ...TODOS_WIDGET, component: TodosWidget }, TODOS_WIDGET.owner);
