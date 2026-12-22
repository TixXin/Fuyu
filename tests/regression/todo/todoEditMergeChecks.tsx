import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { TodoIslandPage } from "../../../src/desktop/ui/features/todos/island/TodoIslandPage";
import { adoptTodoFileData, switchToTodoFile, todoFileData } from "../../../src/desktop/ui/features/todos/todoStore";
import type { TodoItem } from "../../../src/desktop/ui/features/todos/types";
import { useTodos } from "../../../src/desktop/ui/features/todos/useTodos";
import { getLocalDateString } from "../../../src/desktop/ui/utils/date";
import { click } from "./todoIslandImageChecks";

const noop = () => undefined;

export async function runTodoEditMergeChecks({ check }: { check: (condition: unknown, label: string) => void }) {
  let revision = 1;
  const stored: TodoItem = { id: "e1", title: "买牛奶", completed: false, createdAt: 1, note: "两盒" };
  switchToTodoFile(
    { date: getLocalDateString(), todos: [stored], scheduled: [], archives: [], dailyNote: "", activeTodoId: null },
    revision,
    async () => ({ revision: (revision += 1), conflicts: [], data: null }),
  );

  let live: ReturnType<typeof useTodos>["notebookProps"] | null = null;
  function Harness() {
    const state = useTodos({
      carryOverIncompleteTodos: true, projects: [], onProjectsChange: noop, onStartTodo: noop, onMissingSaveDirectory: noop,
    });
    live = state.notebookProps;
    return <TodoIslandPage {...state.notebookProps} enableTodoReorder scrollStartRows={5} />;
  }

  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  const saved = () => live!.todos.find((todo) => todo.id === "e1")!;
  const elsewhere = (change: { title?: string; note?: string }) =>
    act(async () => {
      const data = todoFileData()!;
      adoptTodoFileData({ ...data, todos: data.todos.map((todo) => (todo.id === "e1" ? { ...todo, ...change } : todo)) }, (revision += 1), ["todos"]);
    });
  const type = (input: HTMLInputElement, value: string) =>
    act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, value);
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
  const enter = (input: HTMLInputElement) => act(async () => { input.dispatchEvent(new FocusEvent("focusin", { bubbles: true })); });
  const leave = (input: HTMLInputElement) => act(async () => { input.dispatchEvent(new FocusEvent("focusout", { bubbles: true })); });
  const noteBox = () => host.querySelector<HTMLInputElement>(".todo-subtask-note__input")!;
  const editTitle = async () => {
    await click(host.querySelector<HTMLElement>(".todo-island-row__title"));
    return host.querySelector<HTMLInputElement>(".todo-island-row__input")!;
  };

  try {
    await act(async () => { root.render(<StrictMode><I18nProvider><Harness /></I18nProvider></StrictMode>); });
    await click(host.querySelector<HTMLElement>(".todo-island-row__meta"));

    await enter(noteBox());
    await elsewhere({ note: "三盒" });
    check(noteBox().value === "两盒", "正在编辑备注时，别处的改动不会换掉输入框里的字");
    await leave(noteBox());
    check(saved().note === "三盒" && noteBox().value === "三盒", "备注没改过就离开：不写回，显示别处改好的内容");

    await enter(noteBox());
    await type(noteBox(), "三盒，低脂");
    await elsewhere({ note: "去楼下买" });
    await leave(noteBox());
    check(saved().note === "三盒，低脂 · 去楼下买" && noteBox().value === "三盒，低脂 · 去楼下买", "备注两边都改了：保留正在输入的，别处的接在后面");

    await enter(noteBox());
    await type(noteBox(), "低脂");
    await leave(noteBox());
    check(saved().note === "低脂", "备注只有这边改了：照常保存");

    await editTitle();
    await elsewhere({ title: "买燕麦奶" });
    await leave(host.querySelector<HTMLInputElement>(".todo-island-row__input")!);
    check(saved().title === "买燕麦奶" && saved().note === "低脂", "标题没改过就离开：不盖掉别处改的标题");

    await type(await editTitle(), "买酸奶");
    await elsewhere({ title: "买豆奶" });
    await leave(host.querySelector<HTMLInputElement>(".todo-island-row__input")!);
    check(saved().title === "买酸奶" && saved().note === "低脂 · 买豆奶", "标题两边都改了：保留正在输入的，别处的标题记进备注");

    const imeKey = (input: HTMLInputElement, key: string) =>
      act(async () => { input.dispatchEvent(new KeyboardEvent("keydown", { key, keyCode: 229, bubbles: true, cancelable: true })); });
    noteBox().focus();
    await enter(noteBox());
    await act(async () => { noteBox().dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true })); });
    await type(noteBox(), "di zhi");
    await imeKey(noteBox(), "Enter");
    check(document.activeElement === noteBox() && saved().note === "低脂 · 买豆奶", "备注里用输入法选字按回车：不结束编辑，也不保存");
    await type(noteBox(), "低脂牛奶");
    await leave(noteBox());
    check(saved().note === "低脂牛奶", "备注还在用输入法时离开：已经打出的字照常保存");

    const titleBox = await editTitle();
    await type(titleBox, "suan nai");
    await imeKey(titleBox, "Enter");
    await imeKey(titleBox, "Escape");
    check(host.querySelector(".todo-island-row__input") === titleBox && titleBox.value === "suan nai" && saved().title === "买酸奶", "标题里用输入法按回车、Esc：不结束编辑，也不清空");
    await type(titleBox, "酸奶");
    await leave(titleBox);
    check(saved().title === "酸奶", "标题还在用输入法时离开：已经打出的字照常保存");
  } finally {
    await act(async () => { root.unmount(); });
    host.remove();
  }
}
