import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/features/todos/plugin/widget";
import { defineSlot, type IslandWidgetMeta, type IslandWidgetProps } from "../../../src/desktop/ui/features/plugin-kernel/slots";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { TodoIslandPage } from "../../../src/desktop/ui/features/todos/island/TodoIslandPage";
import { todosIsland } from "../../../src/desktop/ui/features/todos/plugin/islandState";
import { addDays } from "../../../src/desktop/ui/features/todos/schedule";
import {
  ACTIVE_TODO_STORAGE_KEY,
  DAILY_NOTE_STORAGE_KEY,
  SCHEDULED_TODOS_STORAGE_KEY,
  TODO_ARCHIVE_STORAGE_KEY,
  TODO_DATE_STORAGE_KEY,
  TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY,
  TODO_NOTES_SEEDED_STORAGE_KEY,
  TODO_NOTES_STORAGE_KEY,
  TODOS_STORAGE_KEY,
} from "../../../src/desktop/ui/features/todos/storage";
import type { ScheduledTodo, TodoItem } from "../../../src/desktop/ui/features/todos/types";
import type { TodoApiHandlers } from "../../../src/desktop/ui/features/todos/useTodoApiHandlers";
import { useTodos } from "../../../src/desktop/ui/features/todos/useTodos";
import { getLocalDateString } from "../../../src/desktop/ui/utils/date";

type CheckFn = (condition: unknown, label: string) => void;

const STORAGE_KEYS = [
  TODO_DATE_STORAGE_KEY,
  TODOS_STORAGE_KEY,
  SCHEDULED_TODOS_STORAGE_KEY,
  TODO_ARCHIVE_STORAGE_KEY,
  DAILY_NOTE_STORAGE_KEY,
  TODO_NOTES_STORAGE_KEY,
  TODO_NOTES_SEEDED_STORAGE_KEY,
  ACTIVE_TODO_STORAGE_KEY,
  TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY,
];

export const wait = (ms: number) =>
  act(async () => {
    await new Promise((resolve) => setTimeout(resolve, ms));
  });

export const settle = async (done: () => boolean, ms = 2000) => {
  for (let spent = 0; !done() && spent < ms; spent += 50) await wait(50);
};

let scrollEvents = 0;
document.addEventListener("scroll", () => { scrollEvents += 1; }, true);
const nextFrame = () => act(async () => { await new Promise(requestAnimationFrame); });
export const scrollQuiet = async () => {
  for (let round = 0, seen = -1; seen !== scrollEvents && round < 60; round += 1) {
    seen = scrollEvents;
    void document.documentElement.scrollHeight;
    await nextFrame();
    await nextFrame();
  }
};

export const click = (element: HTMLElement | null) =>
  act(async () => {
    element!.click();
  });

const setTextareaValue = (textarea: HTMLTextAreaElement, value: string) =>
  act(async () => {
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(textarea, value);
    textarea.dispatchEvent(new Event("input", { bubbles: true }));
  });

export const pickFiles = (picker: HTMLInputElement, files: File[]) =>
  act(async () => {
    Object.defineProperty(picker, "files", { value: files, configurable: true });
    picker.dispatchEvent(new Event("change", { bubbles: true }));
  });

const pasteInto = (target: HTMLElement, files: File[] = []) =>
  act(async () => {
    const pasteEvent = new Event("paste", { bubbles: true, cancelable: true });
    Object.defineProperty(pasteEvent, "clipboardData", { value: { items: [], files, getData: () => "" } });
    target.dispatchEvent(pasteEvent);
  });

export const pngFile = (name: string, lastModified: number) =>
  new File([new Uint8Array([137, 80, 78, 71])], name, { type: "image/png", lastModified });

const TodosWidgetView = defineSlot<IslandWidgetProps, IslandWidgetMeta>("island.widget/v1")
  .items()
  .find((item) => item.id === "todos")!.component;

export async function runTodoIslandImageChecks({
  keptPath,
  removedPaths,
  pasteCalls,
  check,
}: {
  keptPath: string;
  removedPaths: string[];
  pasteCalls: { ocr?: boolean }[];
  check: CheckFn;
}) {
  const todayDate = getLocalDateString();
  const futureDate = addDays(todayDate, 3);
  for (const key of STORAGE_KEYS) window.localStorage.removeItem(key);
  window.localStorage.setItem(TODO_DATE_STORAGE_KEY, todayDate);
  window.localStorage.setItem(
    TODOS_STORAGE_KEY,
    JSON.stringify([{ id: "img1", title: "跟进群截图", completed: false, createdAt: 1000, note: `先看日志 ![截图](<${keptPath}>) ![截图](</kept/second.png>)` }]),
  );
  window.localStorage.setItem(SCHEDULED_TODOS_STORAGE_KEY, "[]");
  window.localStorage.setItem(TODO_ARCHIVE_STORAGE_KEY, "[]");
  window.localStorage.setItem(DAILY_NOTE_STORAGE_KEY, "");

  let latestTodos: TodoItem[] = [];
  let latestScheduled: ScheduledTodo[] = [];
  let latestDraftDate: string | null = null;
  let pickFutureDate: ((date: string | null) => void) | null = null;
  let latestApi: TodoApiHandlers = {};

  function LiveTodosHarness() {
    const state = useTodos({
      carryOverIncompleteTodos: true,
      projects: [],
      onProjectsChange: () => undefined,
      onStartTodo: () => undefined,
      onMissingSaveDirectory: () => undefined,
    });
    todosIsland.useProvide(state);
    latestTodos = state.notebookProps.todos;
    latestScheduled = state.notebookProps.scheduledTodos;
    latestDraftDate = state.notebookProps.draftDate;
    pickFutureDate = state.notebookProps.onDraftDateChange;
    latestApi = state.apiHandlers;
    return (
      <>
        <TodoIslandPage {...state.notebookProps} enableTodoReorder={true} scrollStartRows={5} />
        <div className="live-widget-host" style={{ width: 248, height: 120 }}>
          <TodosWidgetView size="m" width={248} height={120} />
        </div>
      </>
    );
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

    await pickFiles(filePicker, [pngFile("group-chat.png", 1700000000000)]);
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
    await act(async () => {
      pickFutureDate?.(todayDate);
    });
    await pickFiles(filePicker, [pngFile("old-b.png", 1680000060000), pngFile("old-a.png", 1680000000000)]);
    await settle(() => Boolean(host.querySelector(".todo-note-images__split")));
    await click(host.querySelector<HTMLElement>(".todo-note-images__split"));
    const splitCreated = latestTodos.filter((item) => item.id !== "img1");
    check(
      splitCreated.length === 2 && splitCreated.every((item) => item.createdAt >= beforeSplitNow) && latestDraftDate === null,
      "多张旧截图拆分为待办时 createdAt 使用当前时间而非旧文件修改时间，并重置草稿日期",
    );

    await pasteInto(liveInput);
    await settle(() => liveInput.value === "客户反馈：导出按钮灰置");
    check(
      liveInput.value === "客户反馈：导出按钮灰置" && pasteCalls[pasteCalls.length - 1]?.ocr === true,
      "粘贴系统剪贴板图片时传 ocr=true 并自动完成导入与文字识别",
    );

    await click(host.querySelector<HTMLElement>(".todo-island__composer-media .todo-note-images__remove"));
    await settle(() => removedPaths.includes("/kept/pasted.png"));
    check(removedPaths.includes("/kept/pasted.png"), "草稿中移除粘贴的图片时立即清理 kept 文件");

    await click(host.querySelectorAll<HTMLElement>(".todo-island__tab")[1]);
    await click(host.querySelector<HTMLElement>(".todo-notes__add"));
    await settle(() => Boolean(host.querySelector<HTMLTextAreaElement>(".todo-island__note")));
    const dailyTextarea = host.querySelector<HTMLTextAreaElement>(".todo-island__note")!;
    await pasteInto(dailyTextarea);
    await settle(() => dailyTextarea.value.includes("/kept/pasted_2.png"));
    const savedDailyMarkdown = dailyTextarea.value;
    await setTextareaValue(dailyTextarea, "先剪切挪位置");
    await wait(60);
    await setTextareaValue(dailyTextarea, `调整顺序后\n${savedDailyMarkdown}`);
    await wait(60);
    check(
      pasteCalls[pasteCalls.length - 1]?.ocr === false &&
        !removedPaths.includes("/kept/pasted_2.png") &&
        !host.querySelector(".todo-island__daily .todo-note-images__item--gone"),
      "今日笔记粘贴图片传 ocr=false，且文本框剪切再粘贴回图片标记不会误删 kept 文件",
    );
    await click(host.querySelector<HTMLElement>(".todo-island__daily .todo-note-images__remove"));
    await settle(() => removedPaths.includes("/kept/pasted_2.png"));
    check(
      !dailyTextarea.value.includes("/kept/pasted_2.png") && removedPaths.includes("/kept/pasted_2.png"),
      "今日笔记点缩略图移除按钮时清理无其他引用的 kept 文件",
    );
    await click(host.querySelectorAll<HTMLElement>(".todo-island__tab")[0]);

    const widgetHost = host.querySelector<HTMLElement>(".live-widget-host")!;
    await click(widgetHost.querySelector<HTMLElement>(".todo-widget__add"));
    const widgetInput = widgetHost.querySelector<HTMLInputElement>(".todo-widget__input")!;
    await pasteInto(widgetInput, [new File(["<svg/>"], "bad.svg", { type: "image/svg+xml" })]);
    check(Boolean(widgetHost.querySelector('[role="alert"]')?.textContent?.includes("PNG")), "桌面挂件粘贴不支持的图片格式时显示错误提示");
    await pasteInto(widgetInput);
    await settle(() => widgetInput.value === "客户反馈：导出按钮灰置");
    check(
      Boolean(widgetHost.querySelector(".todo-widget__media")?.textContent?.includes("含图片")),
      "桌面挂件粘贴图片后显示已附图片状态与数量反馈",
    );
    const todosBeforeWidgetSubmit = latestTodos.length;
    await act(async () => {
      widgetInput.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    });
    check(
      latestTodos.length === todosBeforeWidgetSubmit + 1 &&
        Boolean(latestTodos.some((item) => item.note?.includes("/kept/pasted_3.png"))) &&
        !widgetHost.querySelector(".todo-widget__media"),
      "桌面挂件回车提交带图待办后写入备注图片并清空挂件附件状态",
    );
    await pasteInto(widgetInput);
    await settle(() => Boolean(widgetHost.querySelector(".todo-widget__chip-clear")));
    await click(widgetHost.querySelector<HTMLElement>(".todo-widget__chip-clear"));
    await settle(() => removedPaths.includes("/kept/pasted_4.png"));
    check(
      removedPaths.includes("/kept/pasted_4.png") && !widgetHost.querySelector(".todo-widget__media"),
      "桌面挂件点移除附件按钮时立即清理 kept 文件并收起状态条",
    );

    const widgetTodo = latestTodos.find((item) => item.note?.includes("/kept/pasted_3.png"));
    await act(async () => {
      latestApi["todos.remove"]?.({ id: widgetTodo?.id });
    });
    await settle(() => removedPaths.includes("/kept/pasted_3.png"));
    check(
      Boolean(widgetTodo) && !latestTodos.some((item) => item.id === widgetTodo?.id) && removedPaths.includes("/kept/pasted_3.png"),
      "插件或本地接口删掉带图待办时，同样清理不再被引用的 kept 文件",
    );

    const abandonedPicker = host.querySelector<HTMLInputElement>('.todo-island__composer input[type="file"]')!;
    await pickFiles(abandonedPicker, [pngFile("abandoned.png", 1700000090000)]);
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
    for (const key of STORAGE_KEYS) window.localStorage.removeItem(key);
  }
}
