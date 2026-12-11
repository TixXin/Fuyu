import { currentLocale, onLocaleChange } from "./locale.ts";

const en = {
  title: "Pomodoro",
  phase: { focus: "Focus", short: "Short break", long: "Long break" },
  ready: "Ready",
  paused: "Paused",
  awayPaused: { lock: "Paused while locked", sleep: "Paused while asleep" },
  barBreak: "Break",
  roundOf: (n: number) => `Round ${n}`,
  today: (count: number, goal: number) => (goal > 0 ? `Today ${count}/${goal}` : `Today: ${count}`),
  start: "Start",
  pause: "Pause",
  resume: "Resume",
  stop: "Stop",
  skipBreak: "Skip break",
  takeBreak: (kind: "short" | "long", minutes: number) => `${kind === "long" ? "Long break" : "Break"} ${minutes} min`,
  pickTodo: "Pick a todo",
  noTodo: "No todo",
  emptyTodos: "No open todos today.",
  notice: {
    focusDone: "Focus finished",
    breakDone: "Break is over",
    breakStarted: (kind: "short" | "long", minutes: number) => `${kind === "long" ? "Long break" : "Short break"}: ${minutes} min`,
    focusStarted: (n: number) => `Round ${n} started`,
    count: (count: number, goal: number) => (goal > 0 ? `Done today: ${count} of ${goal}` : `Done today: ${count}`),
    goalReached: "Today's goal reached",
    again: "One more round",
    takeBreak: "Take a break",
    awayTitle: (reason: "lock" | "sleep"): string => (reason === "lock" ? "Focus paused while the screen was locked" : "Focus paused while the computer slept"),
    awayBody: (label: string, left: string) => `${label ? `${label} · ` : ""}${left} left`,
    resume: "Resume",
  },
  command: { start: "Start pomodoro", stop: "Stop pomodoro", pause: "Pause or resume pomodoro" },
  set: {
    timingTitle: "Timer",
    focusMinutes: "Focus length",
    shortBreakMinutes: "Short break",
    longBreakMinutes: "Long break",
    roundsBeforeLong: "Long break after",
    minutes: "min",
    rounds: "rounds",
    autoStartBreak: "Start the break automatically when focus ends",
    autoStartFocus: "Start the next round automatically when a break ends",
    pauseWhenAway: "Pause focus while the screen is locked or the computer sleeps",
    awayHint: "Breaks keep counting. When you come back, the island offers to resume.",
    awayUnavailable: "This version of Fuyu cannot tell plugins when the screen locks or the computer sleeps.",
    remindTitle: "Reminders",
    sound: "Play a sound when time is up",
    preview: "Test sound",
    dailyGoal: "Daily goal",
    goalHint: "0 means no goal.",
    displayTitle: "Island page",
    todosExpanded: "Show the todo list expanded",
    barTitle: "Collapsed bar",
    showInBar: "Show the countdown on the collapsed bar",
    barHint: "This version of Fuyu also shows the pomodoro countdown in the built-in timer on the collapsed bar.",
  },
};

const zhCN: typeof en = {
  title: "番茄钟",
  phase: { focus: "专注", short: "短休息", long: "长休息" },
  ready: "准备开始",
  paused: "已暂停",
  awayPaused: { lock: "锁屏时已暂停", sleep: "睡眠时已暂停" },
  barBreak: "休息",
  roundOf: (n: number) => `第 ${n} 轮`,
  today: (count: number, goal: number) => (goal > 0 ? `今日 ${count}/${goal}` : `今日 ${count} 轮`),
  start: "开始",
  pause: "暂停",
  resume: "继续",
  stop: "停止",
  skipBreak: "跳过休息",
  takeBreak: (kind: "short" | "long", minutes: number) => `${kind === "long" ? "长休息" : "休息"} ${minutes} 分钟`,
  pickTodo: "选一条待办",
  noTodo: "不关联待办",
  emptyTodos: "今天没有未完成的待办。",
  notice: {
    focusDone: "专注完成",
    breakDone: "休息结束",
    breakStarted: (kind: "short" | "long", minutes: number) => `开始${kind === "long" ? "长休息" : "短休息"} ${minutes} 分钟`,
    focusStarted: (n: number) => `开始第 ${n} 轮专注`,
    count: (count: number, goal: number) => (goal > 0 ? `今日已完成 ${count} / ${goal} 轮` : `今日已完成 ${count} 轮`),
    goalReached: "达成今日目标",
    again: "再来一轮",
    takeBreak: "休息一下",
    awayTitle: (reason: "lock" | "sleep") => (reason === "lock" ? "锁屏时暂停了专注" : "睡眠时暂停了专注"),
    awayBody: (label: string, left: string) => `${label ? `${label} · ` : ""}还剩 ${left}`,
    resume: "继续专注",
  },
  command: { start: "开始番茄钟", stop: "停止番茄钟", pause: "暂停 / 继续番茄钟" },
  set: {
    timingTitle: "计时",
    focusMinutes: "专注时长",
    shortBreakMinutes: "短休息",
    longBreakMinutes: "长休息",
    roundsBeforeLong: "几轮后长休息",
    minutes: "分钟",
    rounds: "轮",
    autoStartBreak: "专注结束后自动开始休息",
    autoStartFocus: "休息结束后自动开始下一轮",
    pauseWhenAway: "锁屏或睡眠时暂停专注",
    awayHint: "休息照常计时；回来时岛上会提示继续。",
    awayUnavailable: "这一版浮屿还不能告诉插件锁屏和睡眠。",
    remindTitle: "提醒",
    sound: "到点播放提示音",
    preview: "试听",
    dailyGoal: "每日目标轮数",
    goalHint: "0 表示不设目标。",
    displayTitle: "岛上页面",
    todosExpanded: "待办列表默认展开",
    barTitle: "收起条",
    showInBar: "在收起条显示倒计时",
    barHint: "这一版浮屿的内置计时器也会在收起条显示番茄钟的倒计时。",
  },
};

const pick = () => (currentLocale() === "zh-CN" ? zhCN : en);

export let text = pick();

onLocaleChange(() => {
  text = pick();
});

export const PAGE_TITLE = { "zh-CN": zhCN.title, en: en.title };

export const DOCK_LABEL = { "zh-CN": "开始或暂停专注", en: "Start or pause focus" };

export const COMMAND_TITLES = {
  start: { "zh-CN": zhCN.command.start, en: en.command.start },
  stop: { "zh-CN": zhCN.command.stop, en: en.command.stop },
  pause: { "zh-CN": zhCN.command.pause, en: en.command.pause },
};

export const NOTICE_ACTIONS = {
  again: [zhCN.notice.again, en.notice.again],
  takeBreak: [zhCN.notice.takeBreak, en.notice.takeBreak],
  resume: [zhCN.notice.resume, en.notice.resume],
};
