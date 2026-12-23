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

export async function runTodoEditMergeChecks({ removedPaths, check }: { removedPaths: string[]; check: (condition: unknown, label: string) => void }) {
  let revision = 1;
  let refuse: TodoItem[] | null = null;
  const stored: TodoItem = { id: "e1", title: "买牛奶", completed: false, createdAt: 1, note: "两盒" };
  switchToTodoFile(
    { date: getLocalDateString(), todos: [stored], scheduled: [], archives: [], dailyNote: "", activeTodoId: null },
    revision,
    async (change) => {
      const refused = change.todos && refuse;
      if (!refused) return { revision: (revision += 1), conflicts: [], data: null };
      refuse = null;
      return { revision: (revision += 1), conflicts: ["todos"], data: { ...todoFileData()!, todos: refused } };
    },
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

    const noticeText = () => host.querySelector(".todo-data-notice")?.textContent ?? "";
    const dismiss = () => click(host.querySelector<HTMLElement>(".todo-data-notice button"));
    const flip = async (show: () => void) => { await act(async () => { show(); }); };

    await enter(noteBox());
    await type(noteBox(), "低脂，周五买");
    await flip(() => live!.onShowDaily());
    check(saved().note === "低脂，周五买", "备注打到一半换了页：打的字存上了");
    await flip(() => live!.onShowToday());
    await type(await editTitle(), "买两瓶酸奶");
    await flip(() => live!.onShowUpcoming());
    check(saved().title === "买两瓶酸奶", "标题打到一半换了页：打的字存上了");
    await flip(() => live!.onShowToday());
    await type(await editTitle(), "不要的标题");
    await act(async () => { host.querySelector(".todo-island-row__input")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
    await flip(() => live!.onShowDaily());
    check(saved().title === "买两瓶酸奶" && noticeText() === "", "按 Esc 放弃的标题，换页时不会又存上");
    await flip(() => live!.onShowToday());

    await click(host.querySelector<HTMLElement>(".todo-island-row__meta"));
    const long = "长".repeat(985);
    await enter(noteBox());
    await type(noteBox(), long);
    await elsewhere({ note: "去楼下的超市买，记得带上会员卡和袋子" });
    await leave(noteBox());
    check(saved().note!.startsWith(long) && [...saved().note!].length === 1000, "备注放不下：正在输入的留全");
    check(noticeText().includes("买两瓶酸奶") && noticeText().includes("会员卡和袋子"), `备注放不下：提示写明是哪一条、少了哪些字（${noticeText()}）`);
    await flip(() => live!.onShowDaily());
    await flip(() => live!.onShowToday());
    check(noticeText().includes("会员卡和袋子"), "没点知道了就换页：提示还在");
    await dismiss();
    check(noticeText() === "", "点知道了，提示收起");

    await click(host.querySelector<HTMLElement>(".todo-island-row__meta"));
    await enter(noteBox());
    await type(noteBox(), "低脂");
    await leave(noteBox());
    await enter(noteBox());
    await type(noteBox(), "低脂，买两瓶");
    refuse = [{ ...saved(), title: "买燕麦奶" }];
    await leave(noteBox());
    check(saved().note === "低脂，买两瓶" && saved().title === "买燕麦奶", "保存撞上别处的改动：两边的都在");

    const picture = (at: number) => `C:\\kept\\merge-${at}-${"x".repeat(90)}.png`;
    const tags = (from: number, to: number) => Array.from({ length: to - from }, (_, at) => `![图](<${picture(from + at)}>)`).join(" ");
    await elsewhere({ note: tags(0, 7) });
    refuse = [{ ...saved(), note: tags(20, 28) }];
    await act(async () => { live!.onUpdateTodoNote!("e1", tags(0, 8), tags(0, 7)); });
    await act(async () => { await new Promise((resolve) => window.setTimeout(resolve, 0)); });
    check(noticeText().includes(picture(7)) && noticeText().includes("1 张图片"), `两边加的图片放不下：提示写明是哪几张（${noticeText()}）`);
    check(!removedPaths.includes(picture(7)), "提示里说还在的图片，不会被当成没人用的删掉");
    await dismiss();
    await elsewhere({ note: "低脂" });

    const subtaskBox = () => host.querySelector<HTMLInputElement>(".todo-subtask-composer__input")!;
    await type(subtaskBox(), "带袋子");
    await flip(() => live!.onShowDaily());
    await flip(() => live!.onShowToday());
    await click(host.querySelector<HTMLElement>(".todo-island-row__meta"));
    check(subtaskBox().value === "带袋子" && !saved().subtasks, "子任务打到一半换了页：回来还在框里，没有自己加上");
    await type(subtaskBox(), "带两个袋子");
    await act(async () => { subtaskBox().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true })); });
    check(saved().subtasks?.[0]?.title === "带两个袋子" && subtaskBox().value === "", "回车后加成子任务，框清空");
    await type(subtaskBox(), "还没加的");

    const gone = "刚打的字".repeat(200);
    await enter(noteBox());
    await type(noteBox(), gone);
    await act(async () => { adoptTodoFileData({ ...todoFileData()!, todos: [] }, (revision += 1), ["todos"]); });
    check(noticeText().includes("买燕麦奶") && noticeText().includes(gone), "备注打到一半，待办在别处被删：提示写出没存进去的字");
    host.style.cssText = "width: 260px; height: 220px";
    const box = host.querySelector<HTMLElement>(".todo-data-notice")!;
    const frame = host.querySelector<HTMLElement>(".todo-island")!.getBoundingClientRect();
    const button = box.querySelector("button")!.getBoundingClientRect();
    check(box.scrollWidth <= box.clientWidth && box.getBoundingClientRect().top >= frame.top && button.right <= frame.right && button.bottom <= frame.bottom, "没存进去的字很长、窗口很窄时，提示和关闭按钮都不超出岛屿");
    await dismiss();
    check(noticeText().includes("还没加的"), "待办没了，没按回车的子任务也写在提示里");
    await dismiss();
    check(noticeText() === "", "关掉以后不再提示");
  } finally {
    await act(async () => { root.unmount(); });
    host.remove();
  }
}
