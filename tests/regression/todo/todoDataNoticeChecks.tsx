import { act, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { TodoDataNotice } from "../../../src/desktop/ui/features/todos/TodoDataNotice";
import { setTodoStoreNotice, type TodoStoreNotice } from "../../../src/desktop/ui/features/todos/todoStore";

export async function runTodoDataNoticeChecks({ check }: { check: (condition: unknown, label: string) => void }) {
  const show = async (notice: TodoStoreNotice) => {
    setTodoStoreNotice(notice);
    const host = document.createElement("div");
    Object.assign(host.style, { position: "relative", width: "320px", height: "200px" } as CSSProperties);
    document.body.append(host);
    const root = createRoot(host);
    await act(async () => root.render(<I18nProvider><TodoDataNotice /></I18nProvider>));
    return { host, close: async () => { await act(async () => root.unmount()); host.remove(); } };
  };

  const kept = `C:\\Users\\someone\\AppData\\Roaming\\${"long-folder-name-".repeat(4)}\\todos.json.bad-1798000000000`;
  const restored = await show({ kind: "restoredBackup", backupAt: new Date(2026, 11, 21, 9, 30).getTime(), keptFile: kept });
  const notice = restored.host.querySelector<HTMLElement>(".todo-data-notice")!;
  const text = notice.textContent ?? "";
  check(text.includes("2026年12月21日") && text.includes("09:30") && text.includes(kept), `待办从备份恢复后，提示写明是哪一份、损坏的文件在哪（${text}）`);
  check(notice.scrollWidth <= notice.clientWidth && notice.getBoundingClientRect().right <= restored.host.getBoundingClientRect().right, "路径很长时提示会换行，不超出岛屿");
  await act(async () => notice.querySelector("button")!.click());
  check(!restored.host.querySelector(".todo-data-notice"), "点知道了，提示收起");
  await restored.close();

  const old = await show({ kind: "restoredOld", oldDate: "2026-11-03", keptFile: "/home/todos.json.bad-1" });
  check(old.host.textContent?.includes("2026年11月3日") && old.host.textContent.includes("/home/todos.json.bad-1"), `没有备份、改用旧数据时，提示写明旧数据是哪天的（${old.host.textContent}）`);
  await act(async () => old.host.querySelector<HTMLElement>(".todo-data-notice button")!.click());
  await old.close();
}
