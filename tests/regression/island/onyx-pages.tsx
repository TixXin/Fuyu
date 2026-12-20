import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { Cpu, Flame, Sparkles } from "lucide-react";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { applyDocumentSkin } from "../../../src/desktop/ui/lib/theme/useWindowSkin";
import { WidgetFrame } from "../../../src/desktop/ui/components/island-widget/WidgetFrame";
import { CustomPanelPage } from "../../../src/desktop/ui/windows/island/custom-panels/CustomPanelPage";
import { windowSlots } from "../../../src/desktop/ui/features/plugin-kernel/slots";
import { TodoIslandPage } from "../../../src/desktop/ui/features/todos/island/TodoIslandPage";
import type { TodoItem, TodoPageProps } from "../../../src/desktop/ui/features/todos/types";
import { CalendarPanel } from "../../../src/desktop/ui/features/calendar/CalendarPanel";
import type { CalendarEvent, CalendarSnapshot } from "../../../src/desktop/ui/features/calendar/api";
import { CALENDAR_PREFS_KEY } from "../../../src/desktop/ui/features/calendar/storage";
import { TimerPanel } from "../../../src/desktop/ui/features/timer/TimerPanel";
import { BREAK_REMINDERS_KEY, TIMER_RECENTS_KEY } from "../../../src/desktop/ui/features/timer/storage";
import { TIMERS_KEY, TIMERS_MIGRATED_KEY } from "../../../src/desktop/ui/features/timer/store";
import { until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
applyDocumentSkin("onyx");
localStorage.removeItem(CALENDAR_PREFS_KEY);
localStorage.removeItem(BREAK_REMINDERS_KEY);
localStorage.removeItem(TIMERS_KEY);
localStorage.removeItem(TIMERS_MIGRATED_KEY);
localStorage.removeItem(TIMER_RECENTS_KEY);

mockIPC(() => null, { shouldMockEvents: true });
mockWindows("main");

const MetricWidget = () => (
  <WidgetFrame icon={Cpu} title="系统状态" aside="42%">
    <span className="island-widget__big">100%</span>
    <span className="island-widget__sub">已充满</span>
  </WidgetFrame>
);
const StreakWidget = () => (
  <WidgetFrame icon={Flame} title="连续专注" aside="12 天">
    <span className="island-widget__big">48</span>
    <span className="island-widget__sub">距离里程碑</span>
  </WidgetFrame>
);
const NoteWidget = () => (
  <WidgetFrame icon={Sparkles} title="今日焦点">
    <span className="island-widget__headline">曜石主题换皮</span>
    <span className="island-widget__sub">深浅色与液态玻璃均清晰可读</span>
  </WidgetFrame>
);

const registry = windowSlots("island");
registry.add("island.widget/v1", { id: "onyx-metric", sizes: ["s"], label: "系统状态", component: MetricWidget }, "@test/onyx-metric", { external: true });
registry.add("island.widget/v1", { id: "onyx-streak", sizes: ["s"], label: "连续专注", component: StreakWidget }, "@test/onyx-streak", { external: true });
registry.add("island.widget/v1", { id: "onyx-note", sizes: ["m"], label: "今日焦点", component: NoteWidget }, "@test/onyx-note", { external: true });

localStorage.setItem("fuyu-custom-panels", JSON.stringify({
  version: 1,
  panels: [{
    id: "fuyu",
    name: "",
    icon: "star",
    mode: "grid",
    items: [
      { widget: "onyx-metric", size: "s", x: 0, y: 0, w: 15, h: 15 },
      { widget: "onyx-streak", size: "s", x: 16, y: 0, w: 15, h: 15 },
      { widget: "onyx-note", size: "m", x: 32, y: 0, w: 31, h: 15 },
    ],
  }],
}));

const noop = () => {};
const todo = (id: string, title: string, completed = false, project?: string): TodoItem => ({
  id,
  title,
  completed,
  createdAt: 0,
  ...(project ? { project } : {}),
});

const TODO_PROPS: TodoPageProps = {
  todos: [
    todo("t1", "整理曜石主题岛内各页配色与描边", false, "浮屿"),
    todo("t2", "核对浅色与液态玻璃对比度", false, "设计"),
    todo("t3", "补齐回归页与快照", true, "浮屿"),
  ],
  dailyNote: "",
  draft: "",
  activeTodoId: "t1",
  currentDate: "2026-12-20",
  pageMode: "today",
  archives: [],
  selectedArchive: null,
  saveState: "idle",
  enableTodoReorder: true,
  scrollStartRows: 5,
  draftDate: null,
  scheduledTodos: [{ id: "s1", title: "周会评审", date: "2026-12-21", createdAt: 0 }],
  projects: ["浮屿", "设计"],
  canCreateProject: true,
  onDraftChange: noop,
  onDraftDateChange: noop,
  onAddTodo: () => true,
  onCreateProject: () => undefined,
  onShowUpcoming: noop,
  onDeleteScheduledTodo: noop,
  onTagScheduledTodo: noop,
  onToggleTodo: noop,
  onUpdateTodo: noop,
  onTagTodo: noop,
  onStartTodo: noop,
  onDeleteTodo: noop,
  onReorderTodo: noop,
  onSaveToday: noop,
  onShowArchive: noop,
  onShowDaily: noop,
  onShowToday: noop,
  onDailyNoteChange: noop,
  onSelectArchive: noop,
};

const fixedTime = (dayOffset: number, hours: number, minutes = 0) => new Date(2026, 11, 20 + dayOffset, hours, minutes, 0, 0).getTime();
const FIXED_NOW = fixedTime(0, 10, 5);
const calEvent = (title: string, startMs: number, endMs: number, fields: Partial<CalendarEvent> = {}): CalendarEvent => ({
  uid: title,
  title,
  startMs,
  endMs,
  allDay: false,
  location: null,
  meetingLink: null,
  calendar: "工作",
  ...fields,
});
const CALENDAR_SNAPSHOT: CalendarSnapshot = {
  events: [
    calEvent("曜石界面评审", fixedTime(0, 10), fixedTime(0, 11), { location: "会议室 A", meetingLink: "https://vc.feishu.cn/j/123" }),
    calEvent("版本同步会", fixedTime(1, 15), fixedTime(1, 15, 30)),
  ],
  problems: [],
  fetchedAt: FIXED_NOW,
  fromMs: new Date(2026, 10, 1).getTime(),
  toMs: new Date(2027, 1, 1).getTime(),
  sourceCount: 1,
};

function Fixture() {
  return (
    <>
      <div className="onyx-page-frame onyx-page-frame--home" data-page="home">
        <CustomPanelPage panelId="fuyu" motion={false} />
      </div>
      <div className="onyx-page-frame" data-page="todo">
        <TodoIslandPage {...TODO_PROPS} />
      </div>
      <div className="onyx-page-frame" data-page="calendar">
        <CalendarPanel snapshot={CALENDAR_SNAPSHOT} now={FIXED_NOW} onRefresh={noop} onOpenSettings={noop} />
      </div>
      <div className="onyx-page-frame" data-page="timer">
        <TimerPanel isOpen={false} />
      </div>
    </>
  );
}

const automated = new URLSearchParams(location.search).has("test");
await act(async () => {
  createRoot(document.getElementById("fixture")!).render(
    <StrictMode>
      <I18nProvider>
        <Fixture />
      </I18nProvider>
    </StrictMode>,
  );
});

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, label: string) => {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
};

async function runChecks() {
  try {
    await until(() => document.querySelectorAll(".custom-panel__cell").length === 3, 5000);
    check(document.documentElement.dataset.skin === "onyx", "根元素挂上 data-skin=onyx");

    const homeCell = document.querySelector<HTMLElement>('[data-page="home"] .custom-panel__cell')!;
    const homeStyle = getComputedStyle(homeCell);
    check(
      homeStyle.borderRadius === "18px" && homeStyle.borderTopStyle === "solid" && homeStyle.boxShadow.includes("inset"),
      `首页组件卡套用曜石数据卡样式：radius=${homeStyle.borderRadius}`,
    );

    const todoComposer = document.querySelector<HTMLElement>('[data-page="todo"] .todo-island__composer')!;
    const todoRow = document.querySelector<HTMLElement>('[data-page="todo"] .todo-island-row')!;
    const todoDone = document.querySelector<HTMLElement>('[data-page="todo"] .todo-island-row--done')!;
    check(
      getComputedStyle(todoComposer).borderRadius === "10px"
      && getComputedStyle(todoRow).borderRadius === "10px"
      && getComputedStyle(todoRow).borderTopStyle === "solid"
      && getComputedStyle(todoDone).borderColor !== getComputedStyle(todoRow).borderColor,
      "待办输入框与行卡片套用曜石描边与完成态区分",
    );

    const calMonth = document.querySelector<HTMLElement>('[data-page="calendar"] .calendar-month')!;
    const calEventEl = document.querySelector<HTMLElement>('[data-page="calendar"] .calendar-event')!;
    const calToday = document.querySelector<HTMLElement>('[data-page="calendar"] .calendar-month__day--today')!;
    check(
      getComputedStyle(calMonth).borderRadius === "18px"
      && getComputedStyle(calMonth).boxShadow.includes("inset")
      && getComputedStyle(calEventEl).borderRadius === "10px"
      && getComputedStyle(calToday).backgroundColor !== "rgba(0, 0, 0, 0)",
      "日历月视图卡片、日程行与今日强调色符合曜石风格",
    );

    const timerStage = document.querySelector<HTMLElement>('[data-page="timer"] .timer-split__stage')!;
    const timerPreset = document.querySelector<HTMLElement>('[data-page="timer"] .timer-split__preset')!;
    const timerForm = document.querySelector<HTMLElement>('[data-page="timer"] .timer-panel__form')!;
    check(
      getComputedStyle(timerStage).borderRadius === "18px"
      && getComputedStyle(timerStage).boxShadow.includes("inset")
      && getComputedStyle(timerPreset).borderRadius === "16px"
      && getComputedStyle(timerForm).borderRadius === "10px",
      "计时器主舞台、预设卡与输入框符合曜石风格",
    );

    const frames = [...document.querySelectorAll<HTMLElement>(".onyx-page-frame")];
    check(frames.every((frame) => frame.scrollWidth <= frame.clientWidth + 1), "曜石各功能页均无横向溢出");

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
    console.error(error);
  }
}

if (automated) await runChecks();
else {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: false });
  results.textContent = "演示：曜石皮肤下的首页组件、待办、日历与计时器页。加 ?test=1 运行检查。";
}
