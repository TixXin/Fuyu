import { currentLocale } from "./locale.ts";
import type { OffWorkPhase } from "./schedule.ts";

export const PAGE_TITLE = { "zh-CN": "下班倒计时", en: "Off-Work Countdown" } as const;

const zh = {
  phaseTitle: (phase: OffWorkPhase, beforeWork: boolean, inLunch: boolean, holidayName: string | null) => {
    if (phase === "to-lunch") return "距午休";
    if (phase === "to-off-work") return inLunch ? "午休中 · 距下班" : "距下班";
    if (phase === "after-work") return beforeWork ? "距今日上班" : "已下班 · 距下次上班";
    return holidayName ? `${holidayName}假期剩余` : "周末休息剩余";
  },
  barPrefix: (phase: OffWorkPhase, beforeWork: boolean): string => {
    if (phase === "to-lunch") return "午休";
    if (phase === "to-off-work") return "下班";
    if (phase === "after-work") return beforeWork ? "上班" : "下班";
    return "休息";
  },
  offWorkSub: (clock: string) => `距下班 ${clock}`,
  makeupTag: (name: string) => `调休补班${name ? ` · ${name}` : ""}`,
  bigWeekTag: "大周",
  smallWeekTag: "小周",
  progressLabel: "今日工时",
  paydayLabel: "发薪日",
  paydayToday: "今天发薪",
  paydayIn: (days: number) => `还有 ${days} 天`,
  paydayAdjusted: "已调至工作日",
  earningsLabel: "今日已赚",
  earningsDaily: (daily: string, days: number) => `日薪 ${daily}（本月 ${days} 个工作日）`,
  settingsTip: "打开设置",
  scheduleGroup: "上下班与午休",
  workStart: "上班时间",
  workEnd: "下班时间",
  lunchEnabled: "启用午休时段",
  lunchStart: "午休开始",
  lunchEnd: "午休结束",
  showLunchCountdown: "上午优先倒数至午休",
  restGroup: "休息制与法定节假日",
  restMode: "排班方式",
  restDouble: "双休",
  restSingle: "单休（周日休）",
  restAlternate: "大小周",
  bigWeekAnchor: "大周锚点日期",
  bigWeekAnchorHint: "任选一个大周（周六休息）里的日期，插件按双周规律自动推算大小周。",
  useHolidays: "结合法定节假日与调休补班",
  holidaysRefresh: "刷新节假日",
  holidaysRefreshing: "更新中…",
  holidaysReady: (years: number[]) => `已缓存 ${years.join(" / ")} 年节假日`,
  holidaysIdle: "尚未拉取节假日数据",
  holidaysError: (msg: string) => `拉取失败（仍保留已有缓存）：${msg}`,
  paydayGroup: "发薪日与今日已赚",
  paydayEnabled: "显示发薪日倒计时",
  paydayDay: "每月发薪日",
  paydayAdjust: "遇休息日",
  adjustBefore: "提前至工作日",
  adjustAfter: "延后至工作日",
  adjustNone: "不调整",
  showEarnings: "展开页显示「今日已赚」",
  monthlySalary: "月薪（仅本机估算）",
  currency: "货币符号",
  barGroup: "收起条与显示",
  barHint: "「在收起条显示」仅控制折叠态读数，岛上展开页始终可见。",
  showInBar: "在收起条显示",
  barStyle: "收起条样式",
  styleCompact: "仅时间",
  styleIcon: "图标 + 时间",
  styleLabel: "状态 + 时间",
  showSeconds: "显示秒数",
  offWorkBubble: "到点在岛上冒个下班气泡",
  bubbleTitle: "下班啦",
  bubbleBody: "今天辛苦了，记得按时走。",
  bubbleClose: "关闭",
};

const en: typeof zh = {
  phaseTitle: (phase, beforeWork, inLunch, holidayName) => {
    if (phase === "to-lunch") return "Until lunch";
    if (phase === "to-off-work") return inLunch ? "Lunch break · off work" : "Until off work";
    if (phase === "after-work") return beforeWork ? "Until work starts" : "Off work · next shift";
    return holidayName ? `${holidayName} left` : "Weekend left";
  },
  barPrefix: (phase, beforeWork) => {
    if (phase === "to-lunch") return "Lunch";
    if (phase === "to-off-work") return "Off";
    if (phase === "after-work") return beforeWork ? "Start" : "Off";
    return "Rest";
  },
  offWorkSub: (clock) => `Off work in ${clock}`,
  makeupTag: (name) => (name ? `Makeup workday · ${name}` : "Makeup workday"),
  bigWeekTag: "2-day weekend",
  smallWeekTag: "1-day weekend",
  progressLabel: "Today's shift",
  paydayLabel: "Payday",
  paydayToday: "Payday today",
  paydayIn: (days) => (days === 1 ? "In 1 day" : `In ${days} days`),
  paydayAdjusted: "Adjusted to workday",
  earningsLabel: "Earned today",
  earningsDaily: (daily, days) => `${daily}/day (${days} workdays)`,
  settingsTip: "Open settings",
  scheduleGroup: "Work hours & lunch",
  workStart: "Start time",
  workEnd: "End time",
  lunchEnabled: "Include lunch break",
  lunchStart: "Lunch starts",
  lunchEnd: "Lunch ends",
  showLunchCountdown: "Count down to lunch in the morning",
  restGroup: "Weekend pattern & public holidays",
  restMode: "Schedule",
  restDouble: "Sat & Sun off",
  restSingle: "Sun off",
  restAlternate: "Alternate Sat",
  bigWeekAnchor: "2-day weekend anchor",
  bigWeekAnchorHint: "Pick any date in a week where Saturday is off; alternate weeks follow automatically.",
  useHolidays: "Apply statutory holidays and makeup workdays",
  holidaysRefresh: "Refresh holidays",
  holidaysRefreshing: "Refreshing…",
  holidaysReady: (years) => `Cached holidays for ${years.join(" / ")}`,
  holidaysIdle: "Holiday calendar not fetched yet",
  holidaysError: (msg) => `Refresh failed (keeping cache): ${msg}`,
  paydayGroup: "Payday & daily earnings",
  paydayEnabled: "Show payday countdown",
  paydayDay: "Payday of month",
  paydayAdjust: "If payday is a rest day",
  adjustBefore: "Previous workday",
  adjustAfter: "Next workday",
  adjustNone: "Keep date",
  showEarnings: "Show estimated earnings today",
  monthlySalary: "Monthly salary (local estimate)",
  currency: "Currency",
  barGroup: "Collapsed bar & display",
  barHint: "The bar toggle only controls the collapsed chip; the expanded page stays available.",
  showInBar: "Show on collapsed bar",
  barStyle: "Bar style",
  styleCompact: "Time only",
  styleIcon: "Icon + time",
  styleLabel: "Label + time",
  showSeconds: "Show seconds",
  offWorkBubble: "Pop a bubble on the island at clock-out",
  bubbleTitle: "Time to clock out",
  bubbleBody: "Good work today. Head home on time.",
  bubbleClose: "Close",
};

export const text = new Proxy(en, {
  get(_target, prop: keyof typeof en) {
    return (currentLocale() === "zh-CN" ? zh : en)[prop];
  },
});
