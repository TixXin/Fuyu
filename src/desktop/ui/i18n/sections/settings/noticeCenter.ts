export type SettingsNoticeCenterText = {
  title: string;
  hint: string;
  footer: string;
  columns: { source: string; island: string; sound: string; phone: string };
  none: string;
  off: string;
  open: (source: string) => string;
  reminders: string;
  openReminders: string;
  agents: { name: string; hint: string; island: (count: number) => string };
  messages: { name: string; hint: string; island: (count: number) => string };
  todos: { name: string; hint: string; timed: string; deadline: string; wrapUp: string };
  calendar: { name: string; hint: string; meeting: string; countdown: string; holiday: string };
  timer: { name: string; hint: string; done: string; breaks: string };
  system: { name: string; hint: string; island: (count: number) => string };
};

export const zhCN: SettingsNoticeCenterText = {
  title: "谁会提醒你",
  hint: "点一行，去改它什么时候提醒、怎么提醒",
  footer: "「—」表示这一类没有这种提醒方式。",
  columns: { source: "来源", island: "岛上", sound: "声音", phone: "手机" },
  none: "没有这种提醒方式",
  off: "没开",
  open: (source) => `打开「${source}」的提醒设置`,
  reminders: "提醒",
  openReminders: "去通知中心设置",
  agents: { name: "AI Agent", hint: "等你确认、做完、出错、额度快用完", island: (count) => `${count} 种事会弹出` },
  messages: { name: "消息", hint: "QQ、微信、邮箱和其他聊天软件", island: (count) => `接了 ${count} 个来源` },
  todos: { name: "待办", hint: "到点、快到截止日、一天收尾", timed: "到点", deadline: "截止日", wrapUp: "收尾" },
  calendar: { name: "日历", hint: "会议快开始、第二天放假或调休", meeting: "会议横幅", countdown: "会前倒计时", holiday: "放假调休" },
  timer: { name: "计时与休息", hint: "倒计时、番茄钟结束，坐久了起来走走", done: "计时结束", breaks: "休息" },
  system: { name: "系统提示", hint: "音量、亮度、耳机、充电、摄像头和麦克风", island: (count) => `开了 ${count} 种` },
};

export const en: SettingsNoticeCenterText = {
  title: "What can alert you",
  hint: "Click a row to change when and how it alerts you",
  footer: "“—” means this source cannot alert you that way.",
  columns: { source: "Source", island: "On the island", sound: "Sound", phone: "Phone" },
  none: "Not available for this source",
  off: "Off",
  open: (source) => `Open alert settings for ${source}`,
  reminders: "Reminders",
  openReminders: "Set in Notifications",
  agents: { name: "AI Agent", hint: "Waiting for you, finished, failed, quota running low", island: (count) => (count === 1 ? "1 event" : `${count} events`) },
  messages: { name: "Messages", hint: "QQ, WeChat, mail and other chat apps", island: (count) => (count === 1 ? "1 source" : `${count} sources`) },
  todos: { name: "Todos", hint: "Due now, deadline near, end of the day", timed: "Due time", deadline: "Deadline", wrapUp: "End of day" },
  calendar: { name: "Calendar", hint: "A meeting is about to start, a holiday is tomorrow", meeting: "Meeting banner", countdown: "Countdown", holiday: "Holidays" },
  timer: { name: "Timer and breaks", hint: "A timer or pomodoro ends, time to stand up", done: "Timer ends", breaks: "Breaks" },
  system: { name: "System alerts", hint: "Volume, brightness, headphones, charging, camera and microphone", island: (count) => (count === 1 ? "1 kind on" : `${count} kinds on`) },
};
