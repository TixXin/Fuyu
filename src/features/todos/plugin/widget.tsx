import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Check, Image, ListTodo, LoaderCircle, Plus, X } from "lucide-react";
import { clickOnly } from "../../../components/island-widget/clickOnly";
import { WidgetEmpty, WidgetFrame } from "../../../components/island-widget/WidgetFrame";
import { WidgetOpenButton } from "../../../components/island-widget/WidgetOpenButton";
import { useTranslation } from "../../../i18n";
import { runIslandAction } from "../../plugin-kernel/useIslandContributions";
import { defineSlot, type IslandWidgetMeta, type IslandWidgetProps } from "../../plugin-kernel/slots";
import {
  applyOcrToComposerDraft,
  composerFallbackTitle,
  composeTodoNote,
  defaultImageTodoTitle,
  noteImagePaths,
  rebuildOcrDraftNote,
} from "../noteImages.ts";
import { discardTodoImages, useTodoImageUpload, type UploadedTodoImage } from "../useTodoImageUpload";
import { todosIsland } from "./islandState";
import { OPEN_TODOS_ACTION, TODOS_WIDGET } from "./widgets.ts";
import "./widget.css";

const ROW_PX = 24;
const HEAD_PX = 22;

const widgetSlot = defineSlot<IslandWidgetProps, IslandWidgetMeta>("island.widget/v1");

const openTodos = () => void runIslandAction(OPEN_TODOS_ACTION);

function TodosWidget({ height }: IslandWidgetProps) {
  const text = useTranslation();
  const t = text.islandWidgets;
  const island = todosIsland.use();
  const props = island?.notebookProps;
  const todos = props?.todos ?? [];
  const [adding, setAdding] = useState(false);
  const [draft, setDraft] = useState("");
  const [draftNote, setDraftNote] = useState("");
  const [draftImages, setDraftImages] = useState<UploadedTodoImage[]>([]);
  const draftImagesRef = useRef<UploadedTodoImage[]>([]);
  const draftRef = useRef(draft);
  draftRef.current = draft;
  const draftNoteRef = useRef(draftNote);
  draftNoteRef.current = draftNote;

  useEffect(() => {
    return () => {
      if (draftImagesRef.current.length > 0) {
        const abandoned = draftImagesRef.current.map((item) => item.path);
        draftImagesRef.current = [];
        discardTodoImages(abandoned);
      }
    };
  }, []);

  const upload = useTodoImageUpload({
    ocr: true,
    onImported: (items) => {
      let nextDraft = draftRef.current;
      let nextNote = draftNoteRef.current;
      for (const item of items) {
        const merged = applyOcrToComposerDraft({
          draft: nextDraft,
          draftNote: nextNote,
          ocrText: item.text,
          fallbackTitle: defaultImageTodoTitle(text.todoIsland.imageTaskFallback, new Date(item.lastModified)),
        });
        nextDraft = merged.draft;
        nextNote = merged.draftNote;
      }
      const seen = new Set(draftImagesRef.current.map((entry) => entry.path));
      const nextImages = [...draftImagesRef.current, ...items.filter((entry) => !seen.has(entry.path))];
      draftImagesRef.current = nextImages;
      setDraftImages(nextImages);
      setDraftNote(nextNote);
      setDraft(nextDraft);
    },
  });
  const hasMedia = adding && (draftImages.length > 0 || upload.reading || Boolean(upload.error));
  const left = todos.filter((todo) => !todo.completed);
  const rows = Math.max(adding ? 0 : 1, Math.floor((height - HEAD_PX) / ROW_PX) - (adding ? 1 : 0) - (hasMedia ? 1 : 0));
  const shown = [...left, ...todos.filter((todo) => todo.completed)].slice(0, rows);
  const clearImages = () => {
    if (draftImagesRef.current.length === 0) return;
    const removed = draftImagesRef.current.map((item) => item.path);
    draftImagesRef.current = [];
    setDraftImages([]);
    setDraftNote(rebuildOcrDraftNote(draftRef.current, []));
    discardTodoImages(removed);
  };
  const close = () => {
    if (draftImagesRef.current.length > 0) {
      const abandoned = draftImagesRef.current.map((item) => item.path);
      draftImagesRef.current = [];
      discardTodoImages(abandoned);
    }
    setDraftImages([]);
    upload.clearError();
    setAdding(false);
    setDraft("");
    setDraftNote("");
  };
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    event.stopPropagation();
    if (event.key === "Escape") {
      event.preventDefault();
      close();
      return;
    }
    if (event.key !== "Enter" || event.nativeEvent.isComposing || upload.reading) return;
    event.preventDefault();
    const currentImages = draftImagesRef.current;
    const fallback = composerFallbackTitle(draft, currentImages[0], text.todoIsland.imageTaskFallback);
    const title = fallback ?? draft.trim();
    if (!title || !island || !props) return;
    const paths = currentImages.map((item) => item.path);
    const note = currentImages.length > 0 || draftNote.trim()
      ? composeTodoNote(draftNote, paths, text.todoIsland.imageLabel)
      : undefined;
    draftImagesRef.current = [];
    if (note) {
      const keptSet = new Set(noteImagePaths(note));
      const overflow = paths.filter((path) => !keptSet.has(path));
      if (overflow.length > 0) discardTodoImages(overflow);
    }
    island.addTodoOn(title, props.currentDate, note);
    setDraftImages([]);
    upload.clearError();
    setDraft("");
    setDraftNote("");
  };
  const aside = (
    <>
      {todos.length > 0 ? t.content.todosLeft(left.length) : null}
      <button className="island-widget-open todo-widget__add" type="button" aria-label={text.todoIsland.widgetAdd} title={text.todoIsland.widgetAdd} aria-pressed={adding} onClick={clickOnly(() => (adding ? close() : setAdding(true)))}>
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
            if (!draft.trim() && draftImagesRef.current.length === 0 && !upload.reading && !upload.error) close();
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
                onClick={clickOnly(clearImages)}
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
          {shown.map((todo) => (
            <li key={todo.id} className="todo-widget__row" data-done={todo.completed || undefined}>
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
          ))}
        </ul>
      )}
    </WidgetFrame>
  );
}

widgetSlot.add({ ...TODOS_WIDGET, component: TodosWidget }, TODOS_WIDGET.owner);
