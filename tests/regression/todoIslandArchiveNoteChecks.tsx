import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../src/i18n";
import { TodoIslandArchive } from "../../src/features/todos/island/TodoIslandArchive";
import { TodoIslandPage } from "../../src/features/todos/island/TodoIslandPage";
import { addDays } from "../../src/features/todos/schedule";
import { ACTIVE_TODO_STORAGE_KEY, DAILY_NOTE_STORAGE_KEY, SCHEDULED_TODOS_STORAGE_KEY, TODO_ARCHIVE_STORAGE_KEY, TODO_DATE_STORAGE_KEY, TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY, TODOS_STORAGE_KEY } from "../../src/features/todos/storage";
import type { TodoArchive } from "../../src/features/todos/types";
import { useTodos } from "../../src/features/todos/useTodos";
import { getLocalDateString } from "../../src/utils/date";

const STORAGE_KEYS = [TODO_DATE_STORAGE_KEY, TODOS_STORAGE_KEY, SCHEDULED_TODOS_STORAGE_KEY, TODO_ARCHIVE_STORAGE_KEY, DAILY_NOTE_STORAGE_KEY, ACTIVE_TODO_STORAGE_KEY, TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY];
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
    await settle(() => (host.querySelector<HTMLTextAreaElement>(".todo-island__note")?.value ?? "x") === "");
    check(host.querySelector<HTMLTextAreaElement>(".todo-island__note")?.value === "" && !removedPaths.includes(keptPath), "跨天重置后今日笔记清空，但已归档历史笔记引用的截图不会被误删");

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
  } finally {
    try { await act(async () => { root.unmount(); }); } catch { void 0; }
    host.remove();
    for (const key of STORAGE_KEYS) window.localStorage.removeItem(key);
    if (previousLocale === null) window.localStorage.removeItem(LOCALE_STORAGE_KEY);
    else window.localStorage.setItem(LOCALE_STORAGE_KEY, previousLocale);
    window.dispatchEvent(new StorageEvent("storage", { key: LOCALE_STORAGE_KEY, newValue: previousLocale, storageArea: window.localStorage }));
  }
}
