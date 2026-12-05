import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider } from "../../src/i18n";
import type { TodosData } from "../../src/features/todos/api";
import { addDays } from "../../src/features/todos/schedule";
import { adoptTodoFileData, switchToTodoFile } from "../../src/features/todos/todoStore";
import type { TodoItem } from "../../src/features/todos/types";
import { useTodos } from "../../src/features/todos/useTodos";
import { getLocalDateString } from "../../src/utils/date";
import { settle, wait } from "./todoIslandImageChecks";

type CheckFn = (condition: unknown, label: string) => void;

export async function runTodoFileCleanupChecks({ removedPaths, check }: { removedPaths: string[]; check: CheckFn }) {
  const today = getLocalDateString();
  const archivedShot = "/kept/synced-archived.png";
  const droppedShot = "/kept/synced-dropped.png";
  const archived: TodoItem = { id: "sync-done", title: "核对合同", completed: true, createdAt: 1, note: `![截图](<${archivedShot}>)` };
  const dropped: TodoItem = { id: "sync-gone", title: "删掉的", completed: false, createdAt: 2, note: `![截图](<${droppedShot}>)` };
  const initial: TodosData = { date: today, todos: [archived, dropped], scheduled: [], archives: [], dailyNote: "", activeTodoId: null };
  switchToTodoFile(initial, 1, async () => ({ revision: 1, conflicts: [], data: null }));

  function Harness() {
    useTodos({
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
      archives: [{ date: addDays(today, -1), todos: [archived], dailyNote: "", savedAt: 1, savedToDisk: false }],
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
  } finally {
    await act(async () => {
      root.unmount();
    });
    host.remove();
  }
}
