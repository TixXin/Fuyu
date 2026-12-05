import { composeTodoNote, extractOcrTodoFields, formatNoteImage, MAX_OCR_TITLE_CHARS } from "./ocrTodoText.mjs";

const LABELS = {
  note: { "zh-CN": "放进今日笔记", en: "Add to today's note" },
  todo: { "zh-CN": "建成待办", en: "Make a todo" },
  noted: { "zh-CN": "已放进今日笔记", en: "Added to today's note" },
  added: { "zh-CN": "已建成待办", en: "Todo added" },
  shot: { "zh-CN": "截图", en: "Screenshot" },
};

const pick = (text, locale) => (locale === "en" ? text.en : text["zh-CN"]);

export function imageLine(path, locale) {
  return formatNoteImage(path, pick(LABELS.shot, locale));
}

export function todoTitle(context, now = new Date()) {
  const ocr = extractOcrTodoFields(context?.text);
  if (ocr.title) return ocr.title;
  const from = context.source?.title || context.source?.app;
  if (from) {
    const raw = `${pick(LABELS.shot, context.locale)}: ${from}`;
    const chars = [...raw];
    return chars.length <= MAX_OCR_TITLE_CHARS ? raw : `${chars.slice(0, MAX_OCR_TITLE_CHARS - 1).join("").trimEnd()}…`;
  }
  const time = `${String(now.getHours()).padStart(2, "0")}:${String(now.getMinutes()).padStart(2, "0")}`;
  return `${pick(LABELS.shot, context.locale)} ${time}`;
}

export function todoNote(context) {
  const ocr = extractOcrTodoFields(context?.text);
  return composeTodoNote(ocr.note, [context.path], pick(LABELS.shot, context.locale));
}

export function registerTodoScreenshotActions(actions, call) {
  const offNote = actions.register({
    id: "todos.note",
    label: LABELS.note,
    icon: "notebook",
    order: 30,
    keeps: true,
    run: async (context) => {
      await call("setNote", { append: imageLine(context.path, context.locale) });
      return { message: pick(LABELS.noted, context.locale), dismiss: true };
    },
  });
  const offTodo = actions.register({
    id: "todos.todo",
    label: LABELS.todo,
    icon: "list-todo",
    order: 31,
    keeps: true,
    readsText: true,
    run: async (context) => {
      await call("add", { title: todoTitle(context), note: todoNote(context) });
      return { message: pick(LABELS.added, context.locale), dismiss: true };
    },
  });
  return () => {
    offNote();
    offTodo();
  };
}
