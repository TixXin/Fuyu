import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { TodoIslandTasks } from "../../../src/desktop/ui/features/todos/island/TodoIslandTasks";
import { TodoProjectsSection } from "../../../src/desktop/ui/features/todos/TodoProjectsSection";
import { TODO_PREFS_STORAGE_KEY } from "../../../src/desktop/ui/features/todos/storage";
import type { TodoItem } from "../../../src/desktop/ui/features/todos/types";

type CheckFn = (condition: unknown, label: string) => void;

const waitTick = () => new Promise<void>((resolve) => window.setTimeout(resolve, 0));

const centerOf = (element: HTMLElement) => {
  const rect = element.getBoundingClientRect();
  return { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
};

const pointer = (type: string, x: number, y: number) =>
  new PointerEvent(type, { bubbles: true, cancelable: true, button: 0, buttons: type === "pointerup" ? 0 : 1, pointerId: 1, pointerType: "mouse", isPrimary: true, clientX: x, clientY: y });

const todo = (id: string, title: string, project?: string): TodoItem => ({
  id,
  title,
  completed: false,
  createdAt: 1_760_000_000_000,
  ...(project ? { project } : {}),
});

export async function runTodoProjectPinDragChecks({ check }: { check: CheckFn }) {
  const host = document.createElement("div");
  host.className = "island-panel-shell";
  host.style.cssText = "position:fixed;left:24px;top:24px;width:460px;height:420px;z-index:9999;background:#141518;";
  document.body.append(host);
  const root = createRoot(host);
  const prevPrefs = localStorage.getItem(TODO_PREFS_STORAGE_KEY);

  try {
    const pinnedCalls: string[] = [];
    const reorderProjectCalls: string[] = [];
    const reorderTodoCalls: string[] = [];
    const moveTodoProjectCalls: string[] = [];
    const todos = [
      todo("t1", "整理纪要", "组会"),
      todo("t2", "写引言", "论文"),
      todo("t3", "补实验", "论文"),
      todo("t4", "买咖啡", "杂事"),
    ];

    const mountTasks = async () => {
      await act(async () => {
        root.render(
          <StrictMode>
            <I18nProvider>
              <TodoIslandTasks
                todos={todos}
                editable
                draft=""
                draftDate={null}
                currentDate="2026-11-09"
                activeTodoId={null}
                enableTodoReorder
                scrollStartRows={10}
                onDraftChange={() => {}}
                onDraftDateChange={() => {}}
                onAddTodo={() => true}
                projects={["组会", "论文", "杂事"]}
                pinnedProjects={["组会"]}
                onTogglePinProject={(name) => pinnedCalls.push(name)}
                onReorderProject={(source, target) => reorderProjectCalls.push(`${source}->${target}`)}
                onToggleTodo={() => {}}
                onUpdateTodo={() => {}}
                onTagTodo={() => {}}
                onStartTodo={() => {}}
                onDeleteTodo={() => {}}
                onReorderTodo={(source, target) => reorderTodoCalls.push(`${source}->${target}`)}
                onMoveTodoProject={(id, project) => moveTodoProjectCalls.push(`${id}->${project ?? "inbox"}`)}
              />
            </I18nProvider>
          </StrictMode>,
        );
      });
    };

    localStorage.setItem(TODO_PREFS_STORAGE_KEY, JSON.stringify({ sortBy: "manual" }));
    await mountTasks();

    const headingBtn = (label: string) => host.querySelector<HTMLButtonElement>(`.todo-project-heading button[aria-label="${label}"]`);
    check(
      headingBtn("上移项目「组会」")?.disabled
        && headingBtn("下移项目「组会」")?.disabled
        && headingBtn("取消置顶「组会」")?.getAttribute("aria-pressed") === "true"
        && headingBtn("上移项目「论文」")?.disabled
        && !headingBtn("下移项目「论文」")?.disabled
        && !headingBtn("上移项目「杂事」")?.disabled
        && headingBtn("下移项目「杂事」")?.disabled,
      "项目分组标题按置顶/普通分区分别限制上下移边界，已置顶项显示高亮取消置顶按钮",
    );

    await act(async () => { headingBtn("置顶项目「论文」")?.click(); });
    await act(async () => { headingBtn("下移项目「论文」")?.click(); });
    check(
      pinnedCalls.includes("论文") && reorderProjectCalls.includes("论文->杂事"),
      "项目分组标题按钮可触发置顶与同区调序",
    );

    const chipOf = (name: string) => host.querySelector<HTMLButtonElement>(`.todo-project-filter__chip[data-todo-project-chip="${name}"]`)!;
    const inboxChip = host.querySelector<HTMLButtonElement>('.todo-project-filter__chip[data-todo-project-drop=""]')!;
    const fromChip = centerOf(chipOf("杂事"));
    const toChip = centerOf(chipOf("论文"));
    await act(async () => {
      chipOf("杂事").dispatchEvent(pointer("pointerdown", fromChip.x, fromChip.y));
      chipOf("杂事").dispatchEvent(pointer("pointermove", toChip.x, toChip.y));
      chipOf("杂事").dispatchEvent(pointer("pointerup", toChip.x, toChip.y));
      await waitTick();
    });
    check(reorderProjectCalls.includes("杂事->论文"), "拖动项目芯片到另一个项目芯片会触发重排");

    await act(async () => { chipOf("论文").click(); });
    check(chipOf("论文").getAttribute("aria-pressed") === "true", "芯片拖拽结束后第一次轻点其他芯片筛选立即生效，不被残留的 suppressClick 吞掉");

    await act(async () => { host.querySelector<HTMLButtonElement>(".todo-project-filter__chip")?.click(); });

    await act(async () => {
      chipOf("杂事").dispatchEvent(pointer("pointerdown", fromChip.x, fromChip.y));
      chipOf("杂事").dispatchEvent(pointer("pointermove", toChip.x, toChip.y));
      chipOf("杂事").dispatchEvent(pointer("pointercancel", toChip.x, toChip.y));
    });
    await act(async () => { chipOf("组会").click(); });
    check(chipOf("组会").getAttribute("aria-pressed") === "true", "芯片拖拽被 pointercancel 中断后紧接着点击筛选仍立即生效");

    await act(async () => { host.querySelector<HTMLButtonElement>(".todo-project-filter__chip")?.click(); });

    const gripOf = (id: string) => host.querySelector<HTMLButtonElement>(`[data-todo-id="${id}"] .todo-island-row__grip`)!;
    const t2Grip = gripOf("t2");
    const t2Pos = centerOf(t2Grip);
    const t3Pos = centerOf(host.querySelector<HTMLElement>('[data-todo-id="t3"]')!);
    const inboxPos = centerOf(inboxChip);
    await act(async () => { t2Grip.dispatchEvent(pointer("pointerdown", t2Pos.x, t2Pos.y)); });
    await act(async () => { t2Grip.dispatchEvent(pointer("pointermove", t3Pos.x, t3Pos.y)); });
    await act(async () => { t2Grip.dispatchEvent(pointer("pointerup", inboxPos.x, inboxPos.y)); });
    check(
      moveTodoProjectCalls.includes("t2->inbox") && !reorderTodoCalls.includes("t2->t3"),
      "待办快速划过其他行后落在「临时」芯片松手时，以最终落点为准迁到临时而非落回旧行",
    );

    localStorage.setItem(TODO_PREFS_STORAGE_KEY, JSON.stringify({ sortBy: "createdDesc" }));
    await act(async () => { root.render(<div />); });
    await mountTasks();

    const createdGrip = gripOf("t2");
    check(Boolean(createdGrip), "按创建时间排序且存在项目时，仍显示抓手用于跨项目拖拽");
    const createdPos = centerOf(createdGrip);
    const miscChipPos = centerOf(chipOf("杂事"));
    await act(async () => { createdGrip.dispatchEvent(pointer("pointerdown", createdPos.x, createdPos.y)); });
    await act(async () => { createdGrip.dispatchEvent(pointer("pointermove", miscChipPos.x, miscChipPos.y)); });
    await act(async () => { createdGrip.dispatchEvent(pointer("pointerup", miscChipPos.x, miscChipPos.y)); });
    check(moveTodoProjectCalls.includes("t2->杂事"), "按创建时间排序时仍可将待办拖到其他项目芯片改分类");

    const beforeReorderCount = reorderTodoCalls.length;
    const t3CreatedPos = centerOf(host.querySelector<HTMLElement>('[data-todo-id="t3"]')!);
    await act(async () => { createdGrip.dispatchEvent(pointer("pointerdown", createdPos.x, createdPos.y)); });
    await act(async () => { createdGrip.dispatchEvent(pointer("pointermove", t3CreatedPos.x, t3CreatedPos.y)); });
    await act(async () => { createdGrip.dispatchEvent(pointer("pointerup", t3CreatedPos.x, t3CreatedPos.y)); });
    check(reorderTodoCalls.length === beforeReorderCount, "按创建时间排序时拖到其他待办行不会误触发组内重排");

    await act(async () => {
      root.render(
        <StrictMode>
          <I18nProvider>
            <TodoProjectsSection
              projects={[
                { id: "p1", name: "组会", pinned: true },
                { id: "p2", name: "论文" },
                { id: "p3", name: "杂事" },
              ]}
            />
          </I18nProvider>
        </StrictMode>,
      );
    });
    const settingsBtn = (label: string) => host.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`);
    check(
      settingsBtn("取消置顶「组会」")?.getAttribute("aria-pressed") === "true"
        && settingsBtn("取消置顶「组会」")?.classList.contains("todo-projects__button--active")
        && settingsBtn("下移「组会」")?.disabled
        && settingsBtn("上移「论文」")?.disabled
        && !settingsBtn("下移「论文」")?.disabled
        && !settingsBtn("上移「杂事」")?.disabled
        && settingsBtn("下移「杂事」")?.disabled,
      "设置页项目列表同步展示置顶状态并按置顶/普通分区禁用跨区上下移按钮",
    );
  } finally {
    if (prevPrefs === null) localStorage.removeItem(TODO_PREFS_STORAGE_KEY);
    else localStorage.setItem(TODO_PREFS_STORAGE_KEY, prevPrefs);
    await act(async () => { root.unmount(); });
    host.remove();
  }
}
