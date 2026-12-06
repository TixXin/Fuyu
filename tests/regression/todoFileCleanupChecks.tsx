import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider } from "../../src/i18n";
import type { TodosData } from "../../src/features/todos/api";
import { addDays } from "../../src/features/todos/schedule";
import {
  TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY,
  TODO_PREFS_STORAGE_KEY,
  TODO_SAVE_DIRECTORY_STORAGE_KEY,
  loadTodoPrefs,
  saveTodoPrefs,
} from "../../src/features/todos/storage";
import { adoptTodoFileData, switchToTodoFile, todoFileData } from "../../src/features/todos/todoStore";
import type { TodoItem } from "../../src/features/todos/types";
import { useTodos } from "../../src/features/todos/useTodos";
import { getLocalDateString } from "../../src/utils/date";
import { settle, wait } from "./todoIslandImageChecks";

type CheckFn = (condition: unknown, label: string) => void;

function withDateAt<T>(isoDate: string, run: () => Promise<T>): Promise<T> {
  const OriginalDate = globalThis.Date;
  const hiddenDescriptor = Object.getOwnPropertyDescriptor(document, "hidden");
  const fixedNow = new OriginalDate(`${isoDate}T10:00:00`).getTime();
  Object.defineProperty(document, "hidden", { value: false, configurable: true });
  globalThis.Date = new Proxy(OriginalDate, {
    construct(target, args) {
      return args.length === 0 ? new target(fixedNow) : (Reflect.construct(target, args) as Date);
    },
    apply() {
      return new OriginalDate(fixedNow).toString();
    },
    get(target, prop, receiver) {
      if (prop === "now") return () => fixedNow;
      return Reflect.get(target, prop, receiver);
    },
  });
  return run().finally(() => {
    globalThis.Date = OriginalDate;
    if (hiddenDescriptor) Object.defineProperty(document, "hidden", hiddenDescriptor);
    else Reflect.deleteProperty(document, "hidden");
  });
}

function restoreStorage(key: string, previous: string | null) {
  if (previous === null) window.localStorage.removeItem(key);
  else window.localStorage.setItem(key, previous);
}

export async function runTodoFileCleanupChecks({
  removedPaths,
  savedMarkdown,
  check,
}: {
  removedPaths: string[];
  savedMarkdown: { directory: string; date: string; content: string }[];
  check: CheckFn;
}) {
  const today = getLocalDateString();
  const yesterday = addDays(today, -1);
  const twoDaysAgo = addDays(today, -2);
  const expiredDate = addDays(today, -120);
  const tomorrow = addDays(today, 1);
  const dayAfter = addDays(today, 2);
  const archivedShot = "/kept/synced-archived.png";
  const droppedShot = "/kept/synced-dropped.png";
  const archived: TodoItem = { id: "sync-done", title: "核对合同", completed: true, createdAt: 1, note: `![截图](<${archivedShot}>)` };
  const dropped: TodoItem = { id: "sync-gone", title: "删掉的", completed: false, createdAt: 2, note: `![截图](<${droppedShot}>)` };
  const initial: TodosData = { date: today, todos: [archived, dropped], scheduled: [], archives: [], dailyNote: "", activeTodoId: null };
  const previousSaveDir = window.localStorage.getItem(TODO_SAVE_DIRECTORY_STORAGE_KEY);
  const previousSignature = window.localStorage.getItem(TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY);
  const previousPrefs = window.localStorage.getItem(TODO_PREFS_STORAGE_KEY);
  window.localStorage.removeItem(TODO_SAVE_DIRECTORY_STORAGE_KEY);
  window.localStorage.removeItem(TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY);
  window.localStorage.removeItem(TODO_PREFS_STORAGE_KEY);

  let revisionSeq = 2;
  switchToTodoFile(initial, 1, async () => ({ revision: (revisionSeq += 1), conflicts: [], data: null }));

  const state: { current: ReturnType<typeof useTodos> | null } = { current: null };
  function Harness() {
    state.current = useTodos({
      carryOverIncompleteTodos: true,
      projects: [],
      onProjectsChange: () => undefined,
      onStartTodo: () => undefined,
      onMissingSaveDirectory: () => undefined,
    });
    return null;
  }

  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  try {
    await act(async () => {
      root.render(
        <StrictMode>
          <I18nProvider>
            <Harness />
          </I18nProvider>
        </StrictMode>,
      );
    });
    const synced: TodosData = {
      ...initial,
      todos: [],
      archives: [{ date: yesterday, todos: [archived], dailyNote: "", savedAt: 1, savedToDisk: false }],
    };
    await act(async () => {
      adoptTodoFileData(synced, 2, ["todos", "archives"]);
    });
    await settle(() => removedPaths.includes(droppedShot));
    await wait(100);
    check(
      removedPaths.includes(droppedShot) && !removedPaths.includes(archivedShot),
      "另一台设备先跨天、同步来的归档还引用着图片时，不因本窗口内存里没有那份归档而删掉 kept 文件",
    );
    check(
      state.current?.notebookProps.archives.length === 1 &&
        state.current.notebookProps.archives[0].date === yesterday &&
        state.current.notebookProps.archives[0].todos[0]?.id === "sync-done",
      "todos.json 外部写入新归档后，岛上窗口内存中的归档列表同步刷新",
    );

    await act(async () => {
      window.localStorage.setItem(TODO_SAVE_DIRECTORY_STORAGE_KEY, "/notes");
      window.dispatchEvent(new StorageEvent("storage", { key: TODO_SAVE_DIRECTORY_STORAGE_KEY }));
    });
    await act(async () => {
      state.current!.notebookProps.onAddTodo(undefined, { title: "今日复盘" });
    });
    await act(async () => {
      state.current!.notebookProps.onSaveToday();
    });
    await settle(() => Boolean(todoFileData()?.archives.some((entry) => entry.date === today)));
    const afterSaveToday = todoFileData()?.archives ?? [];
    check(
      afterSaveToday.some((entry) => entry.date === today && entry.savedToDisk && entry.todos.some((todo) => todo.title === "今日复盘")) &&
        afterSaveToday.some((entry) => entry.date === yesterday && entry.todos.some((todo) => todo.id === "sync-done")) &&
        savedMarkdown.some((entry) => entry.date === today && entry.content === "- [ ] 今日复盘"),
      "同步带来新归档后保存今天，正常导出 Markdown 且保留 todos.json 里同步来的归档与待办",
    );

    await act(async () => {
      window.localStorage.setItem(TODO_SAVE_DIRECTORY_STORAGE_KEY, "");
      window.dispatchEvent(new StorageEvent("storage", { key: TODO_SAVE_DIRECTORY_STORAGE_KEY }));
      saveTodoPrefs({ ...loadTodoPrefs(), archiveRetentionDays: 90 });
      window.dispatchEvent(new StorageEvent("storage", { key: TODO_PREFS_STORAGE_KEY }));
    });
    const currentFile = todoFileData()!;
    await act(async () => {
      adoptTodoFileData(
        {
          ...currentFile,
          archives: [
            ...currentFile.archives,
            {
              date: twoDaysAgo,
              todos: [{ id: "sync-two-days", title: "前日归档", completed: true, createdAt: 3 }],
              dailyNote: "",
              savedAt: 2,
              savedToDisk: false,
            },
            {
              date: expiredDate,
              todos: [{ id: "sync-expired", title: "超期归档", completed: true, createdAt: 4 }],
              dailyNote: "",
              savedAt: 3,
              savedToDisk: false,
            },
          ],
        },
        (revisionSeq += 1),
        ["archives"],
      );
    });
    await act(async () => {
      state.current!.notebookProps.onAddTodo(undefined, { title: "准备跨天" });
    });
    await withDateAt(tomorrow, async () => {
      await act(async () => {
        document.dispatchEvent(new Event("visibilitychange"));
      });
      await settle(() => state.current?.notebookProps.currentDate === tomorrow);
    });
    const afterRollover = todoFileData()?.archives ?? [];
    check(
      afterRollover.some((entry) => entry.date === today && entry.todos.length === 2) &&
        afterRollover.some((entry) => entry.date === yesterday && entry.todos.some((todo) => todo.id === "sync-done")) &&
        afterRollover.some((entry) => entry.date === twoDaysAgo && entry.todos.some((todo) => todo.id === "sync-two-days")) &&
        !afterRollover.some((entry) => entry.date === expiredDate) &&
        !removedPaths.includes(archivedShot),
      "同步带来新归档后本机跨天，同步来的归档和待办仍在，且保留天数过期清理正常生效",
    );

    const beforeStaggered = todoFileData()!;
    await act(async () => {
      adoptTodoFileData(
        {
          ...beforeStaggered,
          archives: [
            {
              date: tomorrow,
              todos: [{ id: "b-first", title: "另一台设备先归档", completed: true, createdAt: 5 }],
              dailyNote: "B 的总结",
              savedAt: 5,
              savedToDisk: false,
            },
            ...beforeStaggered.archives,
          ],
        },
        (revisionSeq += 1),
        ["archives"],
      );
    });
    await withDateAt(dayAfter, async () => {
      await act(async () => {
        document.dispatchEvent(new Event("visibilitychange"));
      });
      await settle(() => state.current?.notebookProps.currentDate === dayAfter);
    });
    const tomorrowArchive = todoFileData()?.archives.find((entry) => entry.date === tomorrow);
    check(
      Boolean(tomorrowArchive?.todos.some((todo) => todo.id === "b-first")) &&
        Boolean(tomorrowArchive?.todos.some((todo) => todo.title === "今日复盘")) &&
        tomorrowArchive?.dailyNote === "B 的总结",
      "另一台设备先对同一天跨天归档并同步过来后，本机再跨天会合并同一天的归档待办与笔记",
    );
  } finally {
    restoreStorage(TODO_SAVE_DIRECTORY_STORAGE_KEY, previousSaveDir);
    restoreStorage(TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY, previousSignature);
    restoreStorage(TODO_PREFS_STORAGE_KEY, previousPrefs);
    await act(async () => {
      root.unmount();
    });
    host.remove();
  }
}
