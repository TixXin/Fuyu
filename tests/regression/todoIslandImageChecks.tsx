import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider } from "../../src/i18n";
import { TodoIslandPage } from "../../src/features/todos/island/TodoIslandPage";
import { addDays } from "../../src/features/todos/schedule";
import {
  ACTIVE_TODO_STORAGE_KEY,
  DAILY_NOTE_STORAGE_KEY,
  SCHEDULED_TODOS_STORAGE_KEY,
  TODO_ARCHIVE_STORAGE_KEY,
  TODO_DATE_STORAGE_KEY,
  TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY,
  TODOS_STORAGE_KEY,
} from "../../src/features/todos/storage";
import type { ScheduledTodo, TodoItem } from "../../src/features/todos/types";
import { useTodos } from "../../src/features/todos/useTodos";
import { getLocalDateString } from "../../src/utils/date";

type CheckFn = (condition: unknown, label: string) => void;

const wait = (ms: number) =>
  act(async () => {
    await new Promise((resolve) => setTimeout(resolve, ms));
  });

const settle = async (done: () => boolean, ms = 2000) => {
  for (let spent = 0; !done() && spent < ms; spent += 50) await wait(50);
};

const click = (element: HTMLElement | null) =>
  act(async () => {
    element!.click();
  });

export async function runTodoIslandImageChecks({
  keptPath,
  removedPaths,
  check,
}: {
  keptPath: string;
  removedPaths: string[];
  check: CheckFn;
}) {
  const todayDate = getLocalDateString();
  const futureDate = addDays(todayDate, 3);
  window.localStorage.setItem(TODO_DATE_STORAGE_KEY, todayDate);
  window.localStorage.setItem(
    TODOS_STORAGE_KEY,
    JSON.stringify([
      {
        id: "img1",
        title: "跟进群截图",
        completed: false,
        createdAt: 1000,
        note: `先看日志 ![截图](<${keptPath}>) ![截图](</kept/second.png>)`,
      },
    ]),
  );
  window.localStorage.setItem(SCHEDULED_TODOS_STORAGE_KEY, "[]");
  window.localStorage.setItem(TODO_ARCHIVE_STORAGE_KEY, "[]");
  window.localStorage.setItem(DAILY_NOTE_STORAGE_KEY, "");
  window.localStorage.removeItem(ACTIVE_TODO_STORAGE_KEY);
  window.localStorage.removeItem(TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY);

  let latestTodos: TodoItem[] = [];
  let latestScheduled: ScheduledTodo[] = [];
  let latestDraftDate: string | null = null;
  let pickFutureDate: ((date: string | null) => void) | null = null;

  function LiveTodosHarness() {
    const state = useTodos({
      carryOverIncompleteTodos: true,
      projects: [],
      onProjectsChange: () => undefined,
      onStartTodo: () => undefined,
      onMissingSaveDirectory: () => undefined,
    });
    latestTodos = state.notebookProps.todos;
    latestScheduled = state.notebookProps.scheduledTodos;
    latestDraftDate = state.notebookProps.draftDate;
    pickFutureDate = state.notebookProps.onDraftDateChange;
    return <TodoIslandPage {...state.notebookProps} enableTodoReorder={true} scrollStartRows={5} />;
  }

  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  try {
    await act(async () => {
      root.render(
        <StrictMode>
          <I18nProvider>
            <LiveTodosHarness />
          </I18nProvider>
        </StrictMode>,
      );
    });

    check(
      Boolean(host.querySelector(".todo-island__image-pick")) && host.querySelector(".todo-island-row__image-badge")?.textContent === "2",
      "添加框有图片上传按钮，含多张图的待办行显示图片数量徽章",
    );
    await click(host.querySelector<HTMLElement>(".todo-island-row__meta"));
    const noteBox = host.querySelector<HTMLInputElement>(".todo-subtask-note__input")!;
    check(
      noteBox.value === "先看日志" && host.querySelectorAll(".todo-note-images__cell").length === 2,
      "展开详情时备注输入框隐藏图片路径代码，缩略图单独展示",
    );
    await click(host.querySelectorAll<HTMLElement>(".todo-note-images__remove")[1]);
    await settle(() => removedPaths.includes("/kept/second.png"));
    check(
      latestTodos[0]?.note === `先看日志 ![截图](<${keptPath}>)` && removedPaths.includes("/kept/second.png"),
      "备注移除单张无其他引用的图片时自动清理 kept 文件",
    );

    const filePicker = host.querySelector<HTMLInputElement>('.todo-island__composer input[type="file"]')!;
    const liveInput = host.querySelector<HTMLInputElement>(".todo-island__composer input:not([type=file])")!;

    await act(async () => {
      pickFutureDate?.(futureDate);
    });
    check(latestDraftDate === futureDate, "添加前已选中未来日期");

    const fakePng = new File([new Uint8Array([137, 80, 78, 71])], "group-chat.png", { type: "image/png", lastModified: 1700000000000 });
    await act(async () => {
      Object.defineProperty(filePicker, "files", { value: [fakePng], configurable: true });
      filePicker.dispatchEvent(new Event("change", { bubbles: true }));
    });
    await settle(() => liveInput.value.includes("核对四季度预算表"));
    check(
      liveInput.value === "王经理 10:02 · 核对四季度预算表" && Boolean(host.querySelector(".todo-island__composer-media img")),
      "上传图片后自动用离线 OCR 提取标题并显示草稿缩略图",
    );
    await act(async () => {
      (host.querySelector(".todo-island__composer") as HTMLFormElement).requestSubmit();
    });
    check(
      latestTodos.length === 1 &&
        latestScheduled.length === 1 &&
        latestScheduled[0]?.date === futureDate &&
        latestScheduled[0]?.note === "王经理 10:02 · 核对四季度预算表 · 抄送财务部 ![截图](</kept/upload_1.png>)" &&
        latestDraftDate === null,
      "选未来日期提交带图待办时进入计划列表并保留备注图片，且提交后重置草稿日期",
    );

    const beforeSplitNow = Date.now();
    const oldShotA = new File([new Uint8Array([137, 80, 78, 71])], "old-a.png", { type: "image/png", lastModified: 1680000000000 });
    const oldShotB = new File([new Uint8Array([137, 80, 78, 71])], "old-b.png", { type: "image/png", lastModified: 1680000060000 });
    await act(async () => {
      pickFutureDate?.(todayDate);
      Object.defineProperty(filePicker, "files", { value: [oldShotB, oldShotA], configurable: true });
      filePicker.dispatchEvent(new Event("change", { bubbles: true }));
    });
    await settle(() => Boolean(host.querySelector(".todo-note-images__split")));
    await click(host.querySelector<HTMLElement>(".todo-note-images__split"));
    const splitCreated = latestTodos.filter((item) => item.id !== "img1");
    check(
      splitCreated.length === 2 &&
        splitCreated.every((item) => item.createdAt >= beforeSplitNow) &&
        latestDraftDate === null,
      "多张旧截图拆分为待办时 createdAt 使用当前时间而非旧文件修改时间，并重置草稿日期",
    );

    await act(async () => {
      const pasteEvent = new Event("paste", { bubbles: true, cancelable: true });
      Object.defineProperty(pasteEvent, "clipboardData", { value: { items: [], files: [], getData: () => "" } });
      liveInput.dispatchEvent(pasteEvent);
    });
    await settle(() => liveInput.value === "客户反馈：导出按钮灰置");
    check(liveInput.value === "客户反馈：导出按钮灰置", "粘贴系统剪贴板图片时同样自动完成导入与文字识别");

    await click(host.querySelector<HTMLElement>(".todo-island__composer-media .todo-note-images__remove"));
    await settle(() => removedPaths.includes("/kept/pasted.png"));
    check(removedPaths.includes("/kept/pasted.png"), "草稿中移除粘贴的图片时立即清理 kept 文件");

    const abandonedShot = new File([new Uint8Array([137, 80, 78, 71])], "abandoned.png", { type: "image/png", lastModified: 1700000090000 });
    await act(async () => {
      Object.defineProperty(filePicker, "files", { value: [abandonedShot], configurable: true });
      filePicker.dispatchEvent(new Event("change", { bubbles: true }));
    });
    await settle(() => host.querySelectorAll(".todo-island__composer-media .todo-note-images__cell").length === 1);
    const countBeforeUnmount = removedPaths.length;
    await act(async () => {
      root.unmount();
    });
    await settle(() => removedPaths.length === countBeforeUnmount + 1);
    check(removedPaths.length === countBeforeUnmount + 1, "待办输入框卸载丢失未提交草稿时自动清理残留图片");
  } finally {
    try {
      await act(async () => {
        root.unmount();
      });
    } catch {
      void 0;
    }
    host.remove();
    window.localStorage.removeItem(TODO_DATE_STORAGE_KEY);
    window.localStorage.removeItem(TODOS_STORAGE_KEY);
    window.localStorage.removeItem(SCHEDULED_TODOS_STORAGE_KEY);
    window.localStorage.removeItem(TODO_ARCHIVE_STORAGE_KEY);
    window.localStorage.removeItem(DAILY_NOTE_STORAGE_KEY);
    window.localStorage.removeItem(ACTIVE_TODO_STORAGE_KEY);
    window.localStorage.removeItem(TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY);
  }
}
