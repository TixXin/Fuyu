import "../../../src/desktop/ui/styles/tokens.css";
import { act, StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import type { CalendarEvent, CalendarSnapshot } from "../../../src/desktop/ui/features/calendar/api";
import { CalendarPanel } from "../../../src/desktop/ui/features/calendar/CalendarPanel";
import { MeetingLine } from "../../../src/desktop/ui/features/calendar/MeetingLine";
import { runMeetingBannerChecks, runTodoLinkChecks, runWeekViewChecks } from "./calendarExtraChecks";
import { CalendarSourcesSection } from "../../../src/desktop/ui/features/calendar/CalendarSourcesSection";
import { CalendarFilterSection } from "../../../src/desktop/ui/features/calendar/CalendarFilterSection";
import { CalendarDemoSection } from "../../../src/desktop/ui/features/calendar/CalendarDemoSection";
import { CALENDAR_PREFS_KEY } from "../../../src/desktop/ui/features/calendar/storage";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settingsDefaults";
import type { IslandSettings } from "../../../src/desktop/ui/lib/settings/types";
import { until } from "../shared/pollUntil";
import { holdLongTimers } from "./heldTimers";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const at = (dayOffset: number, hours: number, minutes = 0) => {
  const date = new Date();
  date.setDate(date.getDate() + dayOffset);
  date.setHours(hours, minutes, 0, 0);
  return date.getTime();
};
const now = at(0, 10, 5);
const event = (title: string, startMs: number, endMs: number, fields: Partial<CalendarEvent> = {}): CalendarEvent => ({
  uid: title, title, startMs, endMs, allDay: false, location: null, meetingLink: null, calendar: "工作", ...fields,
});
const EVENTS: CalendarEvent[] = [
  event("全员假期", at(0, 0), at(1, 0), { allDay: true }),
  event("晨会", at(0, 9), at(0, 9, 30), { meetingLink: "https://meeting.tencent.com/dm/a" }),
  event("设计评审：日历页、会前倒计时和加入会议按钮的最终方案确认与排期", at(0, 10), at(0, 11), { location: "3 楼大会议室", meetingLink: "https://vc.feishu.cn/j/123" }),
  event("1:1", at(1, 15), at(1, 15, 30)),
];
const SNAPSHOT: CalendarSnapshot = { events: EVENTS, problems: [{ sourceId: "x", message: "账号或密码不对" }], fetchedAt: now, fromMs: new Date(new Date(now).getFullYear(), new Date(now).getMonth() - 1, 1).getTime(), toMs: new Date(new Date(now).getFullYear(), new Date(now).getMonth() + 2, 1).getTime(), sourceCount: 2 };

const calls: Array<{ command: string; payload: Record<string, unknown> }> = [];
let sources: Array<{ id: string; kind: string; name: string; url: string; host: string; username: string; calendars?: Array<{ name: string; color?: string | null }> }> = [
  { id: "cal-1", kind: "caldav", name: "飞书", url: "https://caldav.feishu.cn", host: "caldav.feishu.cn", username: "u_abc", calendars: [{ name: "工作", color: "#3b82f6" }, { name: "生日", color: "#ec4899" }] },
];
mockIPC((command, payload) => {
  const args = (payload ?? {}) as Record<string, unknown>;
  calls.push({ command, payload: args });
  if (command === "list_calendar_sources") return sources;
  if (command === "get_calendar_events") {
    return {
      ...SNAPSHOT,
      events: [],
      sourceCount: sources.length,
      problems: [{ sourceId: "cal-1", message: { code: "calendar.status", message: "The calendar answered 400.", args: { status: 400 } } }],
      synced: { "cal-1": now - 3_600_000, "cal-ok": now },
      health: { "cal-1": { status: "networkFailed", lastSuccessAt: now - 3_600_000, firstFailureAt: now - 1_800_000, consecutiveFailures: 3, errorCode: "calendar.status" } },
      refreshEveryMs: 900_000,
    };
  }
  if (command === "remove_calendar_source") {
    sources = sources.filter((source) => source.id !== args.id);
    return null;
  }
  if (command === "add_calendar_source") {
    if (args.secret === "wrong") throw "日历账号或密码不对。";
    const host = String(args.kind) === "ics" ? new URL(String(args.secret).replace("webcal://", "https://")).host : new URL(String(args.url)).host;
    const added = { id: `cal-${sources.length + 2}`, kind: String(args.kind), name: String(args.name), url: String(args.url), host, username: String(args.username) };
    sources = [...sources, added];
    return added;
  }
  if (command === "plugin:opener|open_url") return null;
  return null;
});

let demoSettings: IslandSettings = { ...DEFAULT_SETTINGS, calendarRemindMinutes: 10, calendarShowTitle: true };
function DemoHarness() {
  const [settings, setSettings] = useState(demoSettings);
  return <CalendarDemoSection settings={settings} onSettingsChange={(next) => { demoSettings = next; setSettings(next); }} />;
}

const results = document.getElementById("results")!;
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const setInput = (input: HTMLInputElement, value: string) => {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  setter.call(input, value);
  input.dispatchEvent(new Event("input", { bubbles: true }));
};

try {
  let refreshed = 0;
  let settingsOpened = 0;
  const panel = createRoot(document.getElementById("panel")!);
  await act(async () => {
    panel.render(<StrictMode><I18nProvider><CalendarPanel snapshot={SNAPSHOT} now={now} onRefresh={() => (refreshed += 1)} onOpenSettings={() => (settingsOpened += 1)} /></I18nProvider></StrictMode>);
  });
  const days = [...document.querySelectorAll<HTMLElement>(".calendar-day")];
  const titles = (day: HTMLElement) => [...day.querySelectorAll(".calendar-event__title")].map((title) => title.textContent);
  check(days.length === 2 && days[0].querySelector("h3")?.textContent?.startsWith("今天 · ") && days[1].querySelector("h3")?.textContent?.startsWith("明天 · ") && /\d+月\d+日 周./.test(days[0].querySelector("h3")?.textContent ?? ""), "分今天和明天两组，标题带日期和星期");
  check(titles(days[0]).join("|") === "全员假期|晨会|设计评审：日历页、会前倒计时和加入会议按钮的最终方案确认与排期" && titles(days[1]).join("|") === "1:1", "日程按时间排在对应的一天");
  const rows = [...document.querySelectorAll<HTMLElement>(".calendar-event")];
  check(rows[0].querySelector(".calendar-event__time")?.textContent === "全天" && rows[2].querySelector(".calendar-event__time")?.textContent === "10:00–11:00", "全天日程写「全天」，其他写起止时间");
  check(rows[1].classList.contains("calendar-event--past") && !rows[1].querySelector(".calendar-event__join"), "已结束的日程变淡，不再给加入按钮");
  check(rows[2].classList.contains("calendar-event--now") && rows[2].querySelector(".calendar-event__place")?.textContent === "3 楼大会议室 · 工作", "进行中的日程高亮，下面写地点和日历名");
  const title = rows[2].querySelector<HTMLElement>(".calendar-event__title")!;
  check(title.scrollWidth > title.clientWidth && document.getElementById("panel")!.scrollWidth <= 640, "长标题单行省略，不撑宽页面");
  const joinButton = rows[2].querySelector<HTMLButtonElement>(".calendar-event__join")!;
  check(joinButton.getAttribute("aria-label") === "加入「设计评审：日历页、会前倒计时和加入会议按钮的最终方案确认与排期」的会议", "加入按钮的读屏文字说明是哪个会议");
  await act(async () => { joinButton.click(); });
  await until(() => calls.some((call) => call.command === "plugin:opener|open_url" && JSON.stringify(call.payload).includes("vc.feishu.cn/j/123")));
  check(calls.some((call) => call.command === "plugin:opener|open_url" && JSON.stringify(call.payload).includes("vc.feishu.cn/j/123")), "点加入打开会议链接");
  check(refreshed >= 1, "打开日历页时重新读取日历");
  check(document.querySelector(".calendar-panel__status")?.textContent === "1 个日历没读到，到设置里看看", "有日历读不到时在顶部提示");
  check(document.querySelector(".calendar-problems__item")?.textContent === "日历账号或密码不对", "读不到的日历直接列出名字和原因");
  const cells = () => [...document.querySelectorAll<HTMLButtonElement>(".calendar-month__day")];
  const todayCell = () => document.querySelector<HTMLButtonElement>(".calendar-month__day--today")!;
  check(cells().length === 42 && todayCell()?.getAttribute("aria-current") === "date" && todayCell().getAttribute("aria-label")?.includes("3 个日程"), "月历六周，今天高亮，读屏写出日程数");
  check(cells().every((cell) => cell.querySelector(".calendar-month__lunar")) && document.querySelector(".calendar-month__day--today .calendar-month__dot"), "每天都有农历，有日程的日子有圆点");
  const panelRect = document.getElementById("panel")!.getBoundingClientRect();
  const lastCell = cells()[41].getBoundingClientRect();
  check(lastCell.bottom <= panelRect.bottom + 0.5 && lastCell.right <= panelRect.right + 0.5, "月历整个放得下，不溢出面板");
  const tomorrowCell = cells()[cells().indexOf(todayCell()) + 1];
  await act(async () => { tomorrowCell.click(); });
  const picked = [...document.querySelectorAll<HTMLElement>(".calendar-day")];
  check(picked.length === 1 && !picked[0].querySelector("h3")?.textContent?.startsWith("今天") && titles(picked[0]).join("|") === "1:1", "点某一天，左边只列那天的日程");
  const back = document.querySelector<HTMLButtonElement>(".calendar-month__today")!;
  check(back?.textContent === "今天", "离开今天后出现回到今天的按钮");
  const monthTitle = () => document.querySelector(".calendar-month__title")?.textContent;
  const shownMonth = monthTitle();
  await act(async () => { document.querySelectorAll<HTMLButtonElement>(".calendar-month__turn")[1].click(); });
  check(monthTitle() !== shownMonth, "可以翻到下个月");
  await act(async () => { document.querySelector<HTMLButtonElement>(".calendar-month__today")!.click(); });
  check(monthTitle() === shownMonth && document.querySelectorAll(".calendar-day").length === 2, "回到今天：月份和今天、明天两组都回来");
  await runWeekViewChecks({ calls, check });

  const dateOf = (offset: number) => { const day = new Date(at(offset, 0)); return `${day.getFullYear()}-${String(day.getMonth() + 1).padStart(2, "0")}-${String(day.getDate()).padStart(2, "0")}`; };
  const addedTodos: string[] = [];
  const scheduled = [{ id: "s1", title: "交组会 PPT", date: dateOf(1) }, { id: "s2", title: "14:00 组会", date: dateOf(1) }];
  await act(async () => {
    panel.render(<StrictMode><I18nProvider><CalendarPanel snapshot={SNAPSHOT} now={now} onRefresh={() => {}} onOpenSettings={() => {}}
      todos={{ scheduled, onAdd: (title, date) => addedTodos.push(`${date} ${title}`) }} /></I18nProvider></StrictMode>);
  });
  const tomorrowGroup = document.querySelectorAll<HTMLElement>(".calendar-day")[1];
  const todoRows = [...tomorrowGroup.querySelectorAll<HTMLElement>(".calendar-event--todo")];
  check(titles(tomorrowGroup).join("|") === "交组会 PPT|组会|1:1" && todoRows.length === 2
    && todoRows[0].querySelector(".calendar-event__time")?.textContent === "待办" && todoRows[1].querySelector(".calendar-event__time")?.textContent === "14:00–14:30",
    "计划到明天的待办列在明天，带待办标记；以时间开头的排在那个时间");
  check(todayCell().nextElementSibling?.querySelector(".calendar-month__dot") || tomorrowCell.querySelector(".calendar-month__dot"), "月历上有计划待办的日子有圆点");
  const todoInputs = () => [...document.querySelectorAll<HTMLInputElement>(".calendar-todo-input input")];
  check(todoInputs().length === 2 && todoInputs()[1].getAttribute("aria-label")?.startsWith("给 明天 · "), "今天和明天下面各有一行添加待办，读屏写出是哪天");
  await act(async () => { setInput(todoInputs()[1], "交周报"); });
  await act(async () => { todoInputs()[1].form!.requestSubmit(); });
  await act(async () => { setInput(todoInputs()[0], "  "); });
  await act(async () => { todoInputs()[0].form!.requestSubmit(); });
  check(addedTodos.join("|") === `${dateOf(1)} 交周报` && todoInputs()[1].value === "", "回车把待办加到那一天，输入框清空；空白不加");
  const yesterdayCell = cells()[cells().indexOf(todayCell()) - 1];
  await act(async () => { yesterdayCell.click(); });
  check(document.querySelectorAll(".calendar-day").length === 1 && todoInputs().length === 0, "过去的日子没有添加待办");
  await act(async () => { document.querySelector<HTMLButtonElement>(".calendar-month__today")!.click(); });

  const dedupEvents: CalendarEvent[] = [
    event("跨端例会", at(0, 14), at(0, 15), { uid: "feishu-1", calendar: "飞书", location: "线上会议室", meetingLink: null }),
    event("跨端例会", at(0, 14), at(0, 15), { uid: "outlook-1", calendar: "Outlook", location: null, meetingLink: "https://vc.feishu.cn/j/dup" }),
    event("跨端例会", at(0, 16), at(0, 17), { uid: "outlook-2", calendar: "Outlook", location: "线上会议室" }),
    event("小王生日", at(0, 0), at(1, 0), { uid: "bday-1", allDay: true, calendar: "生日" }),
    event("团队活动", at(1, 10), at(1, 11), { uid: "holiday-1", calendar: "中国节假日" }),
  ];
  const dedupSnapshot: CalendarSnapshot = { ...SNAPSHOT, events: dedupEvents, problems: [], calendarColors: { 飞书: "#3b82f6", Outlook: "#10b981" } };
  localStorage.removeItem(CALENDAR_PREFS_KEY);
  await act(async () => {
    panel.render(<StrictMode><I18nProvider><CalendarPanel snapshot={dedupSnapshot} now={now} onRefresh={() => {}} onOpenSettings={() => {}} /></I18nProvider></StrictMode>);
  });
  const mergedTodayRows = [...document.querySelectorAll<HTMLElement>(".calendar-day")[0].querySelectorAll<HTMLElement>(".calendar-event")];
  const mergedRow = mergedTodayRows.find((row) => row.querySelector(".calendar-event__time")?.textContent === "14:00–15:00");
  check(
    mergedTodayRows.length === 3
      && mergedRow?.querySelector(".calendar-event__location")?.textContent === "线上会议室"
      && mergedRow?.querySelector(".calendar-event__sources")?.textContent === "飞书 · Outlook"
      && mergedRow?.querySelector(".calendar-event__place")?.getAttribute("title") === "已合并 2 个来源：飞书、Outlook"
      && Boolean(mergedRow?.querySelector(".calendar-event__join"))
      && todayCell().getAttribute("aria-label")?.includes("3 个日程"),
    "多来源重复日程默认合并为一条，保留非空地点与会议链接并标出两个来源，不同时间的不合并",
  );

  localStorage.setItem(CALENDAR_PREFS_KEY, JSON.stringify({ mergeDuplicateEvents: false }));
  await act(async () => {
    panel.render(<StrictMode><I18nProvider><CalendarPanel key="unmerged" snapshot={dedupSnapshot} now={now} onRefresh={() => {}} onOpenSettings={() => {}} /></I18nProvider></StrictMode>);
  });
  check(document.querySelectorAll<HTMLElement>(".calendar-day")[0].querySelectorAll(".calendar-event").length === 4, "关闭合并重复日程后，两个来源各自列出");

  localStorage.setItem(CALENDAR_PREFS_KEY, JSON.stringify({ mergeDuplicateEvents: true, hiddenCalendars: ["生日", "中国节假日"] }));
  await act(async () => {
    panel.render(<StrictMode><I18nProvider><CalendarPanel key="hidden" snapshot={dedupSnapshot} now={now} onRefresh={() => {}} onOpenSettings={() => {}} /></I18nProvider></StrictMode>);
  });
  const afterHideToday = [...document.querySelectorAll<HTMLElement>(".calendar-day")[0].querySelectorAll(".calendar-event__title")].map((el) => el.textContent);
  const afterHideTomorrow = [...document.querySelectorAll<HTMLElement>(".calendar-day")[1].querySelectorAll(".calendar-event")];
  const tomorrowCellAfterHide = cells()[cells().indexOf(todayCell()) + 1];
  check(
    !afterHideToday.includes("小王生日")
      && afterHideToday.length === 2
      && afterHideTomorrow.length === 0
      && !tomorrowCellAfterHide.querySelector(".calendar-month__dot"),
    "隐藏日历后，其日程从今天、明天议程和月历圆点中移除",
  );

  localStorage.setItem(CALENDAR_PREFS_KEY, JSON.stringify({ mergeDuplicateEvents: true, hiddenCalendars: [] }));
  await act(async () => {
    panel.render(<StrictMode><I18nProvider><CalendarPanel key="restored" snapshot={dedupSnapshot} now={now} onRefresh={() => {}} onOpenSettings={() => {}} /></I18nProvider></StrictMode>);
  });
  check(
    [...document.querySelectorAll<HTMLElement>(".calendar-day")[0].querySelectorAll(".calendar-event__title")].map((el) => el.textContent).includes("小王生日")
      && document.querySelectorAll<HTMLElement>(".calendar-day")[1].querySelectorAll(".calendar-event").length === 1,
    "取消隐藏后，日程与月历圆点恢复",
  );
  localStorage.removeItem(CALENDAR_PREFS_KEY);

  const empty = { ...SNAPSHOT, events: [], problems: [], sourceCount: 0 };
  let retried = 0;
  const failure = { code: "calendar.sourcesUnreadable", message: "Could not read the saved calendars." };
  await act(async () => {
    panel.render(<StrictMode><I18nProvider><CalendarPanel snapshot={empty} failure={failure} now={now} onRefresh={() => (retried += 1)} onOpenSettings={() => {}} /></I18nProvider></StrictMode>);
  });
  const failedBox = document.querySelector<HTMLElement>(".calendar-empty--failed");
  check(failedBox?.getAttribute("role") === "alert" && failedBox.querySelector("strong")?.textContent === "这次没读到日历" && failedBox.textContent?.includes("calendar-sources.json")
    && !document.body.textContent?.includes("还没有日历") && !document.querySelector(".calendar-day__empty"), "整次读取失败时说明原因，不显示成「还没有日历」");
  const beforeRetry = retried;
  await act(async () => { failedBox!.querySelector<HTMLButtonElement>(".calendar-empty__primary")!.click(); });
  check(retried > beforeRetry, "读取失败时可以点重试");
  const slow = { ...empty, sourceCount: 1, problems: [{ sourceId: "cal-1", message: { code: "calendar.syncing", message: "Still syncing." }, name: "钉钉" }] };
  await act(async () => {
    panel.render(<StrictMode><I18nProvider><CalendarPanel snapshot={slow} now={now} onRefresh={() => {}} onOpenSettings={() => {}} /></I18nProvider></StrictMode>);
  });
  check(document.querySelector(".calendar-panel__status")?.textContent === "正在同步…" && !document.querySelector(".calendar-empty") && !document.querySelector(".calendar-problems")
    && document.querySelector(".calendar-day__empty")?.textContent === "正在同步日历，读完会自动显示", "日历响应慢时写「正在同步」，不当成没有日历");

  let added = 0;
  await act(async () => {
    panel.render(<StrictMode><I18nProvider><CalendarPanel snapshot={empty} now={now} onRefresh={() => (added += 1)} onOpenSettings={() => (settingsOpened += 1)} /></I18nProvider></StrictMode>);
  });
  const emptyButtons = [...document.querySelectorAll<HTMLButtonElement>(".calendar-empty__actions button")];
  check(document.querySelector(".calendar-empty strong")?.textContent === "还没有日历" && emptyButtons.map((button) => button.textContent).join("|") === "订阅中国节假日|添加工作日历",
    "没加日历时，日历页说明怎么加，并能一键订阅节假日");
  check(document.querySelectorAll(".calendar-month__day").length === 42 && document.querySelector(".calendar-month__lunar") && !document.querySelector(".calendar-day__empty"),
    "没加日历也显示月历和农历，议程里不写「没有日程」");
  const before = added;
  await act(async () => { emptyButtons[0].click(); });
  await until(() => added > before);
  check(calls.some((call) => call.command === "add_calendar_source" && call.payload.secret === "https://calendars.icloud.com/holidays/cn_zh.ics") && added > before, "点订阅节假日后重新读取日历");
  await act(async () => { emptyButtons[1].click(); });
  check(settingsOpened >= 1, "点添加工作日历打开设置");
  sources = sources.filter((source) => source.host !== "calendars.icloud.com");

  const line = createRoot(document.getElementById("line")!);
  await runMeetingBannerChecks({ line, calls, check });
  await runTodoLinkChecks({ line, check });

  const upcoming = { event: EVENTS[2], minutes: 8 };
  await act(async () => { line.render(<I18nProvider><MeetingLine meeting={upcoming} showTitle /></I18nProvider>); });
  const lineTitle = document.querySelector<HTMLElement>(".island-meeting__title")!;
  check(lineTitle.scrollWidth > lineTitle.clientWidth && document.querySelector(".island-meeting__when")?.textContent === "· 8 分钟后", "收起的岛上：标题省略，倒计时始终完整");
  await act(async () => { line.render(<I18nProvider><MeetingLine meeting={{ event: EVENTS[2], minutes: 0 }} showTitle={false} /></I18nProvider>); });
  check(document.querySelector(".island-meeting")?.textContent === "会议· 已开始" && document.querySelector(".island-meeting--started"), "不显示标题时只写「会议」，开始后写「已开始」");

  const settings = createRoot(document.getElementById("settings")!);
  await act(async () => { settings.render(<I18nProvider><CalendarSourcesSection /><CalendarFilterSection /></I18nProvider>); });
  await until(() => document.querySelector(".settings-row__title")?.textContent === "飞书");
  check(document.querySelector(".settings-row__title")?.textContent === "飞书" && document.body.textContent?.includes("u_abc · caldav.feishu.cn"), "列出已添加的日历，只显示账号和网站");
  await until(() => Boolean(document.querySelector(".calendar-source__sync--failed")));
  const lastOk = new Date(now - 3_600_000);
  const lastOkText = `${String(lastOk.getHours()).padStart(2, "0")}:${String(lastOk.getMinutes()).padStart(2, "0")}`;
  check(document.querySelector(".calendar-source__sync--failed")?.textContent?.startsWith("同步失败：日历返回 400。") && document.querySelector(".calendar-source__sync--failed")?.textContent?.includes(lastOkText),
    "设置里每个日历写出同步失败的原因和上次成功的时间");
  const calBadge = document.querySelector(".calendar-source__row-controls .integration-health-badge");
  const calRetry = [...document.querySelectorAll<HTMLButtonElement>(".calendar-source__row-controls .settings-link-button")].find((button) => button.textContent === "重试");
  check(calBadge?.textContent === "网络失败" && calBadge.getAttribute("data-status") === "networkFailed" && Boolean(calRetry),
    "失败的日历源旁显示统一健康状态徽章与重试按钮");
  const beforeRetryCalls = calls.filter((call) => call.command === "get_calendar_events" && call.payload.refresh === true).length;
  await act(async () => { calRetry?.click(); });
  await until(() => calls.filter((call) => call.command === "get_calendar_events" && call.payload.refresh === true).length > beforeRetryCalls);
  check(calls.filter((call) => call.command === "get_calendar_events" && call.payload.refresh === true).length > beforeRetryCalls,
    "点击日历源重试按钮触发立即刷新");
  check(document.body.textContent?.includes("后台每 15 分钟自动同步一次"), "设置里写出自动同步的间隔");
  const expandSub = document.querySelector<HTMLButtonElement>(".calendar-source__expand")!;
  check(expandSub.textContent === "2 个子日历", "有子日历的账号显示子日历数量");
  await act(async () => { expandSub.click(); });
  const birthdayToggle = [...document.querySelectorAll<HTMLButtonElement>(".calendar-sublist__vis")].find((button) => button.getAttribute("aria-label") === "切换显示子日历「生日」")!;
  await act(async () => { birthdayToggle.click(); });
  check(
    birthdayToggle.getAttribute("aria-pressed") === "false"
      && expandSub.textContent === "2 个子日历 · 已隐藏 1"
      && JSON.parse(localStorage.getItem(CALENDAR_PREFS_KEY) ?? "{}").hiddenCalendars.includes("生日"),
    "可单独隐藏账号下的某个子日历，并显示已隐藏数量",
  );
  await act(async () => { birthdayToggle.click(); });
  await act(async () => { expandSub.click(); });
  check(!JSON.parse(localStorage.getItem(CALENDAR_PREFS_KEY) ?? "{}").hiddenCalendars.includes("生日") && expandSub.textContent === "2 个子日历", "取消隐藏子日历后恢复");
  const mergeSwitch = [...document.querySelectorAll<HTMLInputElement>("#settings input[role='switch']")].find((input) => input.closest(".settings-row")?.querySelector(".settings-row__title")?.textContent === "合并多来源重复日程")!;
  check(mergeSwitch.checked === true, "设置 → 日历里有「合并多来源重复日程」开关且默认开启");
  await act(async () => { mergeSwitch.click(); });
  check(mergeSwitch.checked === false && JSON.parse(localStorage.getItem(CALENDAR_PREFS_KEY) ?? "{}").mergeDuplicateEvents === false, "关闭「合并多来源重复日程」会保存到偏好");
  await act(async () => { mergeSwitch.click(); });
  check(!document.querySelector(".calendar-form"), "已经有日历时，添加表单先收着");
  const openForm = async () => {
    if (!document.querySelector(".calendar-form")) await act(async () => { [...document.querySelectorAll<HTMLButtonElement>(".settings-link-button")].find((link) => link.textContent === "添加")!.click(); });
  };
  await openForm();
  const addButton = () => document.querySelector<HTMLButtonElement>(".calendar-form__add")!;
  const inputs = () => [...document.querySelectorAll<HTMLInputElement>(".calendar-form__field input")];
  const labels = () => [...document.querySelectorAll(".calendar-form__field span")].map((label) => label.textContent).join("|");
  const steps = () => document.querySelector(".calendar-form__steps")?.textContent ?? "";
  const pick = async (label: string) => {
    await openForm();
    await act(async () => { document.querySelector<HTMLButtonElement>(".calendar-form .select-control__trigger, .settings-row .select-control__trigger")!.click(); });
    const option = [...document.querySelectorAll<HTMLElement>(".select-control__option")].find((item) => item.textContent?.startsWith(label))!;
    await act(async () => { option.click(); });
  };
  check(labels() === "账号|密码|名称（可不填）" && steps().includes("CalDAV 同步") && addButton().disabled, "默认选飞书：服务器自动填好，只要账号和密码，并写出在飞书里怎么拿");
  await act(async () => { setInput(inputs()[0], "u_new"); setInput(inputs()[1], "pw"); });
  await act(async () => { addButton().click(); });
  await until(() => !document.querySelector(".calendar-form"));
  const feishu = calls.filter((call) => call.command === "add_calendar_source").pop()!.payload;
  check(feishu.kind === "caldav" && feishu.url === "https://caldav.feishu.cn" && feishu.name === "飞书" && feishu.secret === "pw", "选飞书时自动用飞书的服务器，名称不填就叫飞书");
  await pick("企业微信");
  check(labels() === "服务器地址|账号|密码|名称（可不填）", "企业微信的服务器要从企业微信里复制，所以多一个服务器地址");
  await pick("Google");
  check(labels() === "订阅链接|名称（可不填）" && inputs()[0].type === "password" && steps().includes("iCal"), "Google 日历只要订阅链接，链接像密码一样遮住");
  await act(async () => { setInput(inputs()[0], "wrong"); });
  await act(async () => { addButton().click(); });
  await until(() => Boolean(document.querySelector(".calendar-form__error")));
  check(document.querySelector(".calendar-form__error")?.textContent === "日历账号或密码不对。" && inputs()[0].value === "wrong", "读不到时说明原因，填的内容保留");
  await act(async () => { setInput(inputs()[0], "webcal://calendar.google.com/x.ics"); });
  await act(async () => { addButton().click(); });
  await until(() => !document.querySelector(".calendar-form"));
  check(!document.querySelector(".calendar-form__error") && document.body.textContent?.includes("订阅 · calendar.google.com") && !document.querySelector(".calendar-form"), "添加成功后出现在列表里，表单收起");
  await pick("其他");
  await act(async () => { setInput(inputs()[0], "https://dav.example.com"); });
  check(labels() === "地址或链接|账号|密码|名称（可不填）", "其他：粘贴服务器地址时要账号和密码");
  await act(async () => { setInput(inputs()[0], "https://example.com/team.ics"); });
  check(labels() === "地址或链接|名称（可不填）", "其他：粘贴 .ics 链接时就不要账号密码");
  const holidayRow = document.querySelector<HTMLElement>(".calendar-source__region-controls")!;
  await act(async () => { holidayRow.querySelector<HTMLButtonElement>(".select-control__trigger")!.click(); });
  await act(async () => { [...document.querySelectorAll<HTMLElement>(".select-control__option")].find((item) => item.textContent?.startsWith("中国大陆"))!.click(); });
  const holidays = holidayRow.querySelector<HTMLButtonElement>(".settings-link-button")!;
  const beforeHolidays = calls.filter((call) => call.command === "add_calendar_source").length;
  await act(async () => { holidays.click(); });
  await until(() => calls.filter((call) => call.command === "add_calendar_source").length > beforeHolidays);
  const subscribed = calls.filter((call) => call.command === "add_calendar_source").pop()!.payload;
  check(subscribed.secret === "https://calendars.icloud.com/holidays/cn_zh.ics" && subscribed.name === "中国节假日", "一键订阅中国节假日，不用账号");
  const hideHoliday = [...document.querySelectorAll<HTMLButtonElement>(".calendar-source__vis")].find((button) => button.getAttribute("aria-label") === "切换显示日历「中国节假日」")!;
  await act(async () => { hideHoliday.click(); });
  check(
    hideHoliday.getAttribute("aria-pressed") === "false"
      && document.body.textContent?.includes("已隐藏")
      && JSON.parse(localStorage.getItem(CALENDAR_PREFS_KEY) ?? "{}").hiddenCalendars.includes("中国节假日"),
    "订阅类日历可直接点击隐藏，无需删除",
  );
  await act(async () => { hideHoliday.click(); });
  check(hideHoliday.getAttribute("aria-pressed") === "true" && !JSON.parse(localStorage.getItem(CALENDAR_PREFS_KEY) ?? "{}").hiddenCalendars.includes("中国节假日"), "再次点击取消隐藏订阅日历");
  const removeButton = document.querySelector<HTMLButtonElement>(".calendar-source__remove")!;
  check(removeButton.getAttribute("aria-label") === "删除日历「飞书」", "删除按钮的读屏文字说明删哪个日历");
  await act(async () => { removeButton.click(); });
  await until(() => !document.body.textContent?.includes("u_abc"));
  check(!document.body.textContent?.includes("u_abc"), "删除后从列表消失");

  localStorage.setItem(CALENDAR_PREFS_KEY, JSON.stringify({ bannerEnabled: false, countdownFormat: "titleMinutes" }));
  const alerts = createRoot(document.getElementById("alerts")!);
  await act(async () => { alerts.render(<I18nProvider><DemoHarness /></I18nProvider>); });
  const bar = () => document.querySelector<HTMLElement>(".calendar-stage__bar")!;
  const demoButton = () => [...document.querySelectorAll<HTMLButtonElement>(".calendar-stage .settings-link-button")].find((button) => button.textContent === "演示强提醒")!;
  check(bar().textContent === "产品周会· 10 分钟后加入" && document.querySelector(".calendar-stage__caption")?.textContent?.startsWith("示例：14:00 的「产品周会」"),
    "提醒演示：收起的小岛用真的收起条显示示例会议和加入按钮");
  check(demoButton().disabled && document.querySelector(".calendar-stage__note")?.textContent === "会前强提醒关着，打开后才会弹横幅。", "强提醒关着时演示按钮灰掉并说明");
  const thumbs = () => [...document.querySelectorAll<HTMLButtonElement>(".settings-thumbs__item")];
  check(thumbs().map((thumb) => thumb.textContent).join("|") === "产品周会· 10 分钟后标题和倒计时|14:00 产品周会· 10m时间和标题|10m紧凑"
    && thumbs()[0].getAttribute("aria-pressed") === "true", "显示格式是三格缩略图，缩略图就是三种收起条");
  await act(async () => { thumbs()[2].click(); });
  check(JSON.parse(localStorage.getItem(CALENDAR_PREFS_KEY) ?? "{}").countdownFormat === "compact" && bar().querySelector(".island-meeting--compact") && thumbs()[2].getAttribute("aria-pressed") === "true",
    "选紧凑：照旧存进 fuyu-calendar-prefs 的 countdownFormat，演示跟着变");
  const titleSwitch = [...document.querySelectorAll<HTMLInputElement>("#alerts input[role='switch']")].pop()!;
  await act(async () => { titleSwitch.click(); });
  check(demoSettings.calendarShowTitle === false && thumbs()[0].textContent?.startsWith("会议· 10 分钟后"), "关掉显示会议标题，缩略图只写「会议」");
  localStorage.setItem(CALENDAR_PREFS_KEY, JSON.stringify({ ...JSON.parse(localStorage.getItem(CALENDAR_PREFS_KEY) ?? "{}"), bannerEnabled: true, bannerMinutes: 1 }));
  await act(async () => { alerts.render(<I18nProvider><DemoHarness key="banner" /></I18nProvider>); });
  const demoTimers = holdLongTimers();
  try {
    await act(async () => { demoButton().click(); });
    check(bar().classList.contains("calendar-stage__bar--banner") && bar().textContent === "会议 · 1 分钟后立即加入", "点演示强提醒：小岛弹出横幅，不显示标题时写「会议」");
    check(demoTimers.pending() > 0, "横幅演示排上了收回横幅的计时器");
    await demoTimers.fire();
  } finally {
    demoTimers.restore();
  }
  check(!document.querySelector(".calendar-stage__bar--banner") && bar().querySelector(".island-meeting--compact"), "横幅演示完回到收起条");

  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
