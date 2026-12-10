import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { TodoIslandArchive } from "../../../src/desktop/ui/features/todos/island/TodoIslandArchive";
import { TodoIslandPage } from "../../../src/desktop/ui/features/todos/island/TodoIslandPage";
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
import type { TodoArchive } from "../../../src/desktop/ui/features/todos/types";
import { useTodos } from "../../../src/desktop/ui/features/todos/useTodos";
import { getLocalDateString } from "../../../src/desktop/ui/utils/date";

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
const wait = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const settle = async (done: () => boolean, ms = 2000) => { for (let spent = 0; !done() && spent < ms; spent += 50) await wait(50); };
const click = (element: HTMLElement | null) => act(async () => { element!.click(); });

export async function runTodoIslandArchiveNoteChecks({ keptPath, pinned, removedPaths, check }: { keptPath: string; pinned: unknown[]; removedPaths: string[]; check: (condition: unknown, label: string) => void }) {
  const reviewFrame = document.querySelector<HTMLElement>("#frame-review-note")!;
  await settle(() => Boolean(reviewFrame.querySelector(".todo-note-images__item img")));
  const noteRegion = reviewFrame.querySelector<HTMLElement>(".todo-island__review-note");
  const noteBody = reviewFrame.querySelector<HTMLElement>(".todo-island__review-note-body");
  check(
    Boolean(reviewFrame.querySelector(".todo-island-row__title")?.textContent?.includes("排查日切状态")) &&
      noteRegion?.getAttribute("role") === "region" &&
      noteBody?.textContent === "复盘纪要第一行\n第二行结论" &&
      !noteBody?.textContent.includes("![截图]"),
    "回看页在只读待办下方展示当日历史笔记正文，并剥离原始图片标签",
  );
  check(
    Boolean(noteBody) &&
      getComputedStyle(noteBody!).userSelect === "text" &&
      !reviewFrame.querySelector("textarea") &&
      !reviewFrame.querySelector(".todo-note-images__remove"),
    "回看页历史笔记保持只读无编辑框与删除按钮，且正文允许选中复制",
  );
  const pinnedBefore = pinned.length;
  await click(reviewFrame.querySelector<HTMLElement>(".todo-note-images__item"));
  check(
    pinned.length === pinnedBefore + 1 && JSON.stringify(pinned[pinned.length - 1]) === JSON.stringify({ path: keptPath }),
    "回看页历史笔记中的附图缩略图可点击贴到屏幕",
  );

  const previousLocale = window.localStorage.getItem(LOCALE_STORAGE_KEY);
  for (const key of STORAGE_KEYS) window.localStorage.removeItem(key);
  window.localStorage.setItem(TODO_DATE_STORAGE_KEY, addDays(getLocalDateString(), -2));
  window.localStorage.setItem(TODOS_STORAGE_KEY, "[]");
  window.localStorage.setItem(SCHEDULED_TODOS_STORAGE_KEY, "[]");
  window.localStorage.setItem(TODO_ARCHIVE_STORAGE_KEY, "[]");
  window.localStorage.setItem(DAILY_NOTE_STORAGE_KEY, `前日随手记\n记录接口调整\n![截图](<${keptPath}>)`);

  function RolloverHarness() {
    const state = useTodos({ carryOverIncompleteTodos: true, projects: [], onProjectsChange: () => undefined, onStartTodo: () => undefined, onMissingSaveDirectory: () => undefined });
    return <div style={{ width: 260, height: 240 }}><TodoIslandPage {...state.notebookProps} enableTodoReorder={false} scrollStartRows={5} /></div>;
  }

  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  try {
    await act(async () => { root.render(<StrictMode><I18nProvider><RolloverHarness /></I18nProvider></StrictMode>); });
    await click(host.querySelectorAll<HTMLElement>(".todo-island__tab")[1]);
    await settle(() => host.querySelectorAll(".todo-notes__row").length === 1);
    const seededRow = host.querySelector<HTMLElement>(".todo-notes__row")!;
    check(
      seededRow.textContent?.includes("前日随手记") === true &&
        seededRow.textContent?.includes("记录接口调整") === true &&
        !removedPaths.includes(keptPath) &&
        seededRow.scrollWidth <= seededRow.clientWidth + 1,
      "跨天后原有笔记自动迁入独立笔记列表并持续保留，窄窗口不溢出，附图不被误删",
    );

    await click(host.querySelector<HTMLElement>(".todo-notes__add"));
    await settle(() => Boolean(host.querySelector(".todo-notes--editing")));
    await click(host.querySelector<HTMLElement>(".todo-island__back"));
    await settle(() => host.querySelectorAll(".todo-notes__row").length === 1);
    check(host.querySelectorAll(".todo-notes__row").length === 1, "新建空白笔记后直接返回会自动丢弃，不留空条");

    await click(host.querySelector<HTMLElement>(".todo-notes__add"));
    await settle(() => Boolean(host.querySelector<HTMLTextAreaElement>(".todo-island__note")));
    const titleInput = host.querySelector<HTMLInputElement>(".todo-notes__title-input")!;
    const noteEditor = host.querySelector<HTMLTextAreaElement>(".todo-island__note")!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(titleInput, "我的置顶标题");
      titleInput.dispatchEvent(new Event("input", { bubbles: true }));
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(noteEditor, "长期置顶备忘\n过几天再核对");
      noteEditor.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await click(host.querySelector<HTMLElement>(".todo-notes__editor-actions .todo-notes__pin"));
    await click(host.querySelector<HTMLElement>(".todo-island__back"));
    await settle(() => host.querySelectorAll(".todo-notes__row").length === 2);
    const noteRows = [...host.querySelectorAll<HTMLElement>(".todo-notes__row")];
    const sectionLabels = [...host.querySelectorAll<HTMLElement>(".todo-notes__list .todo-island__section-label")].map((el) => el.textContent);
    check(
      sectionLabels.join("|") === "置顶|全部笔记" &&
        noteRows[0].dataset.pinned === "true" &&
        noteRows[0].querySelector(".todo-notes__title")?.textContent === "我的置顶标题" &&
        noteRows[0].querySelector(".todo-notes__preview")?.textContent?.includes("长期置顶备忘") === true &&
        noteRows[1].textContent?.includes("前日随手记") === true,
      "显式标题与置顶分组生效，正文首行自动作为摘要预览",
    );
    await click(noteRows[0].querySelector<HTMLElement>(".todo-notes__delete"));
    await settle(() => host.querySelectorAll(".todo-notes__row").length === 1);
    check(host.querySelectorAll(".todo-notes__row").length === 1 && !host.querySelector(".todo-notes__list .todo-island__section-label"), "删除置顶笔记后列表即时更新且移除置顶分组头");

    await click([...host.querySelectorAll<HTMLElement>(".todo-island__tab")].find((tab) => tab.textContent === "归档")!);
    await settle(() => host.querySelectorAll(".todo-island__archive-day").length === 1);
    const archivedDay = host.querySelector<HTMLElement>(".todo-island__archive-day")!;
    check(
      archivedDay.textContent?.includes("前日随手记 · 记录接口调整") === true &&
        !archivedDay.textContent.includes("![截图]") &&
        !archivedDay.textContent.includes("这天没有记下待办") &&
        archivedDay.scrollWidth <= archivedDay.clientWidth + 1,
      "跨天后纯笔记归档行显示单行笔记摘要且窄窗口不溢出，不再误显示无待办提示",
    );

    await click(archivedDay);
    await settle(() => Boolean(host.querySelector(".todo-island__review-note")));
    const rolledBody = host.querySelector<HTMLElement>(".todo-island__review-note-body")!;
    check(
      !host.querySelector(".todo-island__empty") &&
        rolledBody.textContent === "前日随手记\n记录接口调整" &&
        Boolean(host.querySelector(".todo-note-images__item")) &&
        rolledBody.scrollWidth <= rolledBody.clientWidth + 1,
      "点进纯笔记归档回看时隐藏空待办占位，直接完整展示往日笔记与附图",
    );

    const mixedArchives: TodoArchive[] = [
      { date: "2026-11-05", todos: [{ id: "m1", title: "联调接口", completed: true, createdAt: 1 }, { id: "m2", title: "补文档", completed: false, createdAt: 2 }], dailyNote: `联调通过了长令牌鉴权_${"A".repeat(48)}`, savedAt: 0, savedToDisk: false },
      { date: "2026-11-04", todos: [], dailyNote: `![截图](<${keptPath}>)`, savedAt: 0, savedToDisk: false },
      { date: "2026-11-03", todos: [], dailyNote: "   ", savedAt: 0, savedToDisk: false },
    ];
    window.localStorage.setItem(LOCALE_STORAGE_KEY, "en");
    window.dispatchEvent(new StorageEvent("storage", { key: LOCALE_STORAGE_KEY, newValue: "en", storageArea: window.localStorage }));
    await act(async () => {
      root.render(<StrictMode><I18nProvider><div style={{ width: 240 }}><TodoIslandArchive archives={mixedArchives} showWeekSummary={false} onSelect={() => undefined} /></div></I18nProvider></StrictMode>);
    });
    const enDays = [...host.querySelectorAll<HTMLElement>(".todo-island__archive-day")];
    check(
      enDays.length === 3 &&
        enDays[0].textContent?.includes("补文档") === true &&
        enDays[0].textContent?.includes("1/2") === true &&
        enDays[0].textContent?.includes("联调通过了长令牌鉴权_") === true &&
        enDays[1].textContent?.includes("Has image") === true &&
        enDays[1].textContent?.includes("Note") === true &&
        !enDays[1].textContent?.includes("No tasks were written down") &&
        enDays[2].textContent?.includes("No tasks were written down") === true &&
        host.querySelectorAll("[title]").length === 0 &&
        enDays.every((row) => row.scrollWidth <= row.clientWidth + 1),
      "英文与窄窗口下归档列表同时支持待办加笔记、纯图片笔记与空归档，且无原生 tooltip 与横向溢出",
    );

    const longReviewArchive: TodoArchive = {
      date: "2026-12-06",
      todos: Array.from({ length: 10 }, (_, index) => ({
        id: `lr-${index}`,
        title: `归档待办条目 ${index + 1}`,
        completed: index === 0,
        createdAt: index,
        project: index < 3 ? "浮屿" : index < 6 ? "论文" : "求职",
      })),
      dailyNote: "第一条跨日笔记\n第二条跨日笔记\n第三条跨日笔记",
      savedAt: 0,
      savedToDisk: false,
    };
    const noop = () => undefined;
    await act(async () => {
      root.render(
        <StrictMode>
          <I18nProvider>
            <div style={{ width: 420, height: 240 }}>
              <TodoIslandPage
                todos={[]}
                dailyNote=""
                draft=""
                activeTodoId={null}
                currentDate="2026-12-07"
                pageMode="review"
                archives={[longReviewArchive]}
                selectedArchive={longReviewArchive}
                saveState="idle"
                enableTodoReorder={false}
                scrollStartRows={5}
                draftDate={null}
                scheduledTodos={[]}
                projects={[]}
                canCreateProject={false}
                onDraftChange={noop}
                onDraftDateChange={noop}
                onAddTodo={() => false}
                onCreateProject={() => undefined}
                onShowUpcoming={noop}
                onDeleteScheduledTodo={noop}
                onTagScheduledTodo={noop}
                onToggleTodo={noop}
                onUpdateTodo={noop}
                onTagTodo={noop}
                onStartTodo={noop}
                onDeleteTodo={noop}
                onReorderTodo={noop}
                onSaveToday={noop}
                onShowArchive={noop}
                onShowDaily={noop}
                onShowToday={noop}
                onDailyNoteChange={noop}
                onSelectArchive={noop}
              />
            </div>
          </I18nProvider>
        </StrictMode>,
      );
    });
    const reviewBody = host.querySelector<HTMLElement>(".todo-island__review-body")!;
    const reviewList = host.querySelector<HTMLElement>(".todo-island__review-body .todo-island__list")!;
    const reviewNote = host.querySelector<HTMLElement>(".todo-island__review-note")!;
    check(
      reviewBody.scrollHeight > reviewBody.clientHeight &&
        reviewList.getBoundingClientRect().bottom <= reviewNote.getBoundingClientRect().top + 1,
      "回看页多条分组待办溢出容器时，待办列表完整撑开且不与下方当日笔记重叠",
    );
  } finally {
    try { await act(async () => { root.unmount(); }); } catch { void 0; }
    host.remove();
    for (const key of STORAGE_KEYS) window.localStorage.removeItem(key);
    if (previousLocale === null) window.localStorage.removeItem(LOCALE_STORAGE_KEY);
    else window.localStorage.setItem(LOCALE_STORAGE_KEY, previousLocale);
    window.dispatchEvent(new StorageEvent("storage", { key: LOCALE_STORAGE_KEY, newValue: previousLocale, storageArea: window.localStorage }));
  }
}
