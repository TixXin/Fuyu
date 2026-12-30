import type { TodoColor, TodoPriority, TodoRecurrenceKind } from "../../features/todos/types";
import { formatLunarDate, lunarDayName } from "../../utils/lunar.ts";

export type TodoIslandText = {
  tabsLabel: string;
  today: string;
  tomorrow: string;
  note: string;
  upcoming: string;
  archive: string;
  openCount: (count: number) => string;
  addPlaceholder: string;
  widgetAdd: string;
  widgetOpen: string;
  addPlaceholderFor: (date: string) => string;
  emptyTitle: string;
  emptyHint: string;
  allDoneTitle: string;
  allDoneHint: string;
  notePlaceholder: string;
  save: { idle: string; saving: string; saved: string; needsPath: string; error: string };
  backToArchive: string;
  doneOf: (done: number, total: number) => string;
  noArchives: string;
  noArchiveTasks: string;
  archiveNoteTitle: string;
  notes: {
    newNote: string;
    pinnedSection: string;
    allSection: string;
    pin: string;
    unpin: string;
    deleteNote: string;
    backToNotes: string;
    emptyTitle: string;
    emptyHint: string;
    untitled: string;
    editorPlaceholder: string;
    titleLabel: string;
    titlePlaceholder: string;
    generateTitle: string;
    generatingTitle: string;
    titleAiUnavailable: string;
  };
  inProgress: string;
  inProgressElapsed: (elapsed: string) => string;
  todayDone: (done: number, total: number) => string;
  clearDone: (count: number) => string;
  confirmClearDone: (count: number) => string;
  doneSection: (count: number) => string;
  projectFilter: string;
  allProjects: string;
  noProject: string;
  projectHint: string;
  newProject: string;
  newProjectPlaceholder: string;
  addToProject: (project: string) => string;
  projectCount: (project: string, open: number) => string;
  pinProject: (project: string) => string;
  unpinProject: (project: string) => string;
  moveProjectUp: (project: string) => string;
  moveProjectDown: (project: string) => string;
  renameProject: (project: string) => string;
  renameProjectPlaceholder: string;
  subtaskProgress: (done: number, total: number) => string;
  hasNote: string;
  hasImages: (count: number) => string;
  noteImagePin: string;
  noteImageGone: string;
  removeNoteImage: string;
  imageLabel: string;
  imageTaskFallback: string;
  attachImage: string;
  attachNoteImage: string;
  readingImageText: string;
  splitImagesToTasks: (count: number) => string;
  imageUnsupported: string;
  imageTooLarge: string;
  imageCorrupt: string;
  sort: { manual: string; priority: string; createdDesc: string };
  sortShort: { manual: string; priority: string; createdDesc: string };
  doneDisplay: { fold: string; inline: string; hide: string };
  doneDisplayShort: { fold: string; inline: string; hide: string };
  viewMenu: { label: string; sortGroup: string; doneGroup: string; subtasksGroup: string; expandSubtasks: string; expandSubtasksShort: string };
  addSubtaskPlaceholder: string;
  itemNotePlaceholder: string;
  itemNoteLabel: string;
  tags: {
    menu: (title: string) => string;
    groups: {
      deadline: string;
      time: string;
      priority: string;
      color: string;
      recurrence: string;
    };
    priority: Record<TodoPriority, string>;
    noPriority: string;
    color: Record<TodoColor, string>;
    noColor: string;
    recurrence: Record<TodoRecurrenceKind, string>;
    recurrenceEvery: Record<TodoRecurrenceKind, (interval: number) => string>;
    weekdaysShort: readonly [string, string, string, string, string, string, string];
    weekdaysLabel: readonly [string, string, string, string, string, string, string];
    monthsShort: readonly [string, string, string, string, string, string, string, string, string, string, string, string];
    lunarMonths: readonly [string, string, string, string, string, string, string, string, string, string, string, string];
    lunarDayLabel: (day: number) => string;
    monthDayLabel: (day: number) => string;
    recurrenceOnWeekdays: (weekdays: readonly number[], interval: number) => string;
    recurrenceOnMonthDay: (day: number, interval: number) => string;
    recurrenceOnYearDate: (month: number, day: number, interval: number) => string;
    recurrenceOnLunarDate: (month: number, day: number, interval: number) => string;
    recurrenceSchedule: string;
    changeRecurrenceSchedule: (summary: string) => string;
    recurrenceAnchorSummary: {
      weekdays: (weekdays: readonly number[]) => string;
      monthDay: (day: number) => string;
      yearDate: (month: number, day: number) => string;
      lunarDate: (month: number, day: number) => string;
    };
    scheduleOptionalTimeLabel: string;
    noTimeChip: string;
    recurrenceCount: string;
    changeRecurrenceCount: (count: number) => string;
    unlimitedRecurrence: string;
    recurrenceTimes: (count: number) => string;
    customRecurrenceCount: string;
    noRecurrence: string;
    hoverColor: (colorName: string) => string;
    hoverTime: (time: string) => string;
    hoverDeadline: (date: string) => string;
    deadline: string;
    changeDeadline: (date: string) => string;
    clearDeadline: string;
    time: string;
    changeTime: (time: string) => string;
    clearTime: string;
    customTime: string;
    setTime: string;
    dueToday: string;
    dueTomorrow: string;
    dueOn: (dateText: string) => string;
    overdue: (days: number) => string;
    carriedDays: (days: number) => string;
    dueTitle: string;
    dueTitleAny: string;
  };
  reminders: {
    ahead: (minutes: number) => string;
    dueNow: string;
    overdueMinutes: (minutes: number) => string;
    wrapUp: (openCount: number) => string;
    deadlineToday: string;
    deadlineTomorrow: string;
    deadlineApproaching: (days: number) => string;
    deadlineOverdue: (days: number) => string;
    badgeApproaching: (minutes: number) => string;
    badgeDue: string;
    badgeOverdue: (minutes: number) => string;
  };
  weekSummary: {
    label: string;
    done: string;
    doneWithFocus: (focus: string) => string;
    duration: (hours: number, minutes: number) => string;
    dayDone: (weekday: string, count: number) => string;
    projectsLabel: string;
  };
};

const shortDuration = (hours: number, minutes: number) => (hours > 0 ? `${hours}h ${String(minutes).padStart(2, "0")}m` : `${minutes}m`);
const ZH_WEEKDAYS_SHORT = ["一", "二", "三", "四", "五", "六", "日"] as const;
const EN_WEEKDAYS_LABEL = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] as const;
const EN_MONTHS_SHORT = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"] as const;
const ordinalEn = (day: number): string => {
  const mod100 = day % 100;
  if (mod100 >= 11 && mod100 <= 13) return `${day}th`;
  if (day % 10 === 1) return `${day}st`;
  if (day % 10 === 2) return `${day}nd`;
  if (day % 10 === 3) return `${day}rd`;
  return `${day}th`;
};

export const zhCN: TodoIslandText = {
  tabsLabel: "待办页面",
  today: "今天",
  tomorrow: "明天",
  note: "笔记",
  upcoming: "已安排",
  archive: "归档",
  openCount: (count) => `${count} 个未完成`,
  addPlaceholder: "添加待办，回车保存",
  widgetAdd: "添加待办",
  widgetOpen: "打开待办",
  addPlaceholderFor: (date) => `添加 ${date} 的待办`,
  emptyTitle: "今天还很轻",
  emptyHint: "在上面输入一件事，回车添加",
  allDoneTitle: "今天的待办都做完了",
  allDoneHint: "在上面继续添加，或去归档回看",
  notePlaceholder: "写点今天的笔记…",
  save: {
    idle: "保存今天的清单为 Markdown",
    saving: "正在保存…",
    saved: "已保存",
    needsPath: "还没设置保存位置，点这里去设置",
    error: "保存失败，点这里重试",
  },
  backToArchive: "返回归档",
  doneOf: (done, total) => `完成 ${done}/${total}`,
  noArchives: "还没有保存过的清单",
  noArchiveTasks: "这天没有记下待办",
  archiveNoteTitle: "当日笔记",
  notes: {
    newNote: "新建笔记",
    pinnedSection: "置顶",
    allSection: "全部笔记",
    pin: "置顶笔记",
    unpin: "取消置顶",
    deleteNote: "删除笔记",
    backToNotes: "返回笔记列表",
    emptyTitle: "还没有笔记",
    emptyHint: "跨天不会清空，常看的备忘可以置顶",
    untitled: "空白笔记",
    editorPlaceholder: "写点什么…（支持粘贴或拖入图片）",
    titleLabel: "笔记标题",
    titlePlaceholder: "添加标题（可选，留空默认取正文首行）",
    generateTitle: "用 AI 生成标题",
    generatingTitle: "正在生成标题…",
    titleAiUnavailable: "请先在「设置 → AI 服务」里配置服务或本地模型",
  },
  inProgress: "进行中",
  inProgressElapsed: (elapsed) => `进行中 · ${elapsed}`,
  todayDone: (done, total) => `今天完成 ${done}/${total}`,
  clearDone: (count) => (count > 0 ? `清除已完成（${count} 件）` : "清除已完成"),
  confirmClearDone: (count) => (count > 0 ? `确认清除（${count} 件）` : "确认清除"),
  doneSection: (count) => `已完成 ${count}`,
  projectFilter: "按项目筛选",
  allProjects: "全部",
  noProject: "临时",
  projectHint: "开头写 #项目名 加空格，就归到这个项目，例如「#论文 写引言」；没有的项目会新建",
  newProject: "新建项目",
  newProjectPlaceholder: "项目名，回车保存",
  addToProject: (project) => `新待办加到「${project}」`,
  projectCount: (project, open) => `${project}，${open} 件未完成`,
  pinProject: (project) => `置顶项目「${project}」`,
  unpinProject: (project) => `取消置顶「${project}」`,
  moveProjectUp: (project) => `上移项目「${project}」`,
  moveProjectDown: (project) => `下移项目「${project}」`,
  renameProject: (project) => `重命名项目「${project}」`,
  renameProjectPlaceholder: "项目名，回车确认",
  subtaskProgress: (done, total) => `子步骤已完成 ${done}/${total}`,
  hasNote: "含备注",
  hasImages: (count) => (count > 1 ? `含 ${count} 张图片` : "含图片"),
  noteImagePin: "贴到屏幕上看",
  noteImageGone: "这张截图已经删了",
  removeNoteImage: "移除这张图片",
  imageLabel: "截图",
  imageTaskFallback: "图片待办",
  attachImage: "上传或粘贴图片（自动识别文字）",
  attachNoteImage: "添加备注图片",
  readingImageText: "正在识别文字…",
  splitImagesToTasks: (count) => `逐张建待办（${count}）`,
  imageUnsupported: "只支持 PNG、JPEG、WebP、GIF 或 BMP 图片",
  imageTooLarge: "图片超过 25 MB，请裁剪后再试",
  imageCorrupt: "无法读取这张图片，文件可能已损坏或尺寸过大",
  sort: {
    manual: "排序：手动顺序",
    priority: "排序：按优先级",
    createdDesc: "排序：创建时间（新 → 旧）",
  },
  sortShort: {
    manual: "手动",
    priority: "优先级",
    createdDesc: "最新",
  },
  doneDisplay: {
    fold: "已完成：折叠到底部",
    inline: "已完成：留在原位",
    hide: "已完成：隐藏",
  },
  doneDisplayShort: {
    fold: "折叠",
    inline: "原位",
    hide: "隐藏",
  },
  viewMenu: {
    label: "排序与显示方式",
    sortGroup: "排序方式",
    doneGroup: "已完成显示",
    subtasksGroup: "子任务",
    expandSubtasks: "默认展开子任务",
    expandSubtasksShort: "展开子任务",
  },
  addSubtaskPlaceholder: "添加子步骤，回车继续",
  itemNotePlaceholder: "添加一行简短备注…",
  itemNoteLabel: "任务备注",
  tags: {
    menu: (title) => `「${title}」的优先级、颜色和重复`,
    groups: { deadline: "截止日", time: "时间", priority: "优先级", color: "颜色", recurrence: "重复" },
    priority: { high: "高优先级", medium: "中优先级", low: "低优先级" },
    noPriority: "不设优先级",
    color: { red: "红色", orange: "橙色", yellow: "黄色", green: "绿色", blue: "蓝色", purple: "紫色" },
    noColor: "不设颜色",
    recurrence: { daily: "每天重复", workdays: "法定工作日重复", weekly: "每周重复", monthly: "每月重复", yearly: "每年重复", lunarYearly: "每年重复（农历）" },
    recurrenceEvery: {
      daily: (n) => `每 ${n} 天重复`,
      workdays: (n) => `每 ${n} 个法定工作日重复`,
      weekly: (n) => `每 ${n} 周重复`,
      monthly: (n) => `每 ${n} 个月重复`,
      yearly: (n) => `每 ${n} 年重复`,
      lunarYearly: (n) => `每 ${n} 年重复（农历）`,
    },
    weekdaysShort: ZH_WEEKDAYS_SHORT,
    weekdaysLabel: ["周一", "周二", "周三", "周四", "周五", "周六", "周日"],
    monthsShort: ["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"],
    lunarMonths: ["正月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "冬月", "腊月"],
    lunarDayLabel: (day) => lunarDayName(day),
    monthDayLabel: (day) => `${day}日`,
    recurrenceOnWeekdays: (weekdays, n) => {
      const names = weekdays.map((day) => ZH_WEEKDAYS_SHORT[day - 1]).filter(Boolean).join("、");
      return n > 1 ? `每 ${n} 周（周${names}）重复` : `每周${names}重复`;
    },
    recurrenceOnMonthDay: (day, n) => (n > 1 ? `每 ${n} 个月 ${day} 日重复` : `每月 ${day} 日重复`),
    recurrenceOnYearDate: (month, day, n) => (n > 1 ? `每 ${n} 年 ${month} 月 ${day} 日重复` : `每年 ${month} 月 ${day} 日重复`),
    recurrenceOnLunarDate: (month, day, n) => (n > 1 ? `每 ${n} 年农历${formatLunarDate(month, day)}重复` : `每年农历${formatLunarDate(month, day)}重复`),
    recurrenceSchedule: "循环节点与时间…",
    changeRecurrenceSchedule: (summary) => `循环节点（${summary}）…`,
    recurrenceAnchorSummary: {
      weekdays: (weekdays) => {
        const shown = weekdays.slice(0, 2).map((day) => ZH_WEEKDAYS_SHORT[day - 1]).filter(Boolean).join("、");
        return weekdays.length > 2 ? `周${shown} +${weekdays.length - 2}` : `周${shown}`;
      },
      monthDay: (day) => `${day}日`,
      yearDate: (month, day) => `${month}月${day}日`,
      lunarDate: (month, day) => formatLunarDate(month, day),
    },
    scheduleOptionalTimeLabel: "提醒时间（可选）",
    noTimeChip: "不设",
    recurrenceCount: "重复次数…",
    changeRecurrenceCount: (count) => `重复次数（剩 ${count} 次）…`,
    unlimitedRecurrence: "不限次数",
    recurrenceTimes: (count) => `${count} 次`,
    customRecurrenceCount: "自定义重复次数",
    noRecurrence: "取消重复",
    hoverColor: (colorName) => `颜色：${colorName}`,
    hoverTime: (time) => `时间：${time}`,
    hoverDeadline: (date) => `截止日：${date}`,
    deadline: "截止日…",
    changeDeadline: (date) => `更改截止日（${date}）`,
    clearDeadline: "清除截止日",
    time: "定在几点…",
    changeTime: (time) => `改时间（${time}）`,
    clearTime: "清除时间",
    customTime: "自定义时间",
    setTime: "设定",
    dueToday: "今天截止",
    dueTomorrow: "明天截止",
    dueOn: (dateText) => `${dateText}截止`,
    overdue: (days) => `逾期 ${days} 天`,
    carriedDays: (days) => `已顺延 ${days} 天`,
    dueTitle: "高优先级待办今天到期",
    dueTitleAny: "已安排的待办今天到期",
  },
  reminders: {
    ahead: (minutes) => `${minutes} 分钟后`,
    dueNow: "时间到了",
    overdueMinutes: (minutes) => `已超时 ${minutes} 分钟`,
    wrapUp: (openCount) => `今天还有 ${openCount} 件没做完`,
    deadlineToday: "待办今天截止",
    deadlineTomorrow: "待办明天截止",
    deadlineApproaching: (days) => `待办还有 ${days} 天截止`,
    deadlineOverdue: (days) => `待办已逾期 ${days} 天`,
    badgeApproaching: (minutes) => `${minutes}m 后`,
    badgeDue: "已到点",
    badgeOverdue: (minutes) => `超时 ${minutes}m`,
  },
  weekSummary: {
    label: "本周小结",
    done: "本周完成",
    doneWithFocus: (focus) => `本周完成 · 专注 ${focus}`,
    duration: shortDuration,
    dayDone: (weekday, count) => `${weekday}完成 ${count} 件`,
    projectsLabel: "本周专注最多的项目",
  },
};

export const en: TodoIslandText = {
  tabsLabel: "Todo pages",
  today: "Today",
  tomorrow: "Tomorrow",
  note: "Note",
  upcoming: "Upcoming",
  archive: "Archive",
  openCount: (count) => `${count} open`,
  addPlaceholder: "Add a task, press Enter",
  widgetAdd: "Add a task",
  widgetOpen: "Open tasks",
  addPlaceholderFor: (date) => `Add a task for ${date}`,
  emptyTitle: "A light day so far",
  emptyHint: "Type a task above and press Enter",
  allDoneTitle: "All done for today",
  allDoneHint: "Add another task above, or check the archive",
  notePlaceholder: "Notes for today…",
  save: {
    idle: "Save today's list as Markdown",
    saving: "Saving…",
    saved: "Saved",
    needsPath: "No save folder yet; click to set one",
    error: "Could not save; click to try again",
  },
  backToArchive: "Back to the archive",
  doneOf: (done, total) => `${done} of ${total} done`,
  noArchives: "No saved lists yet",
  noArchiveTasks: "No tasks were written down",
  archiveNoteTitle: "Daily note",
  notes: {
    newNote: "New note",
    pinnedSection: "Pinned",
    allSection: "All notes",
    pin: "Pin note",
    unpin: "Unpin note",
    deleteNote: "Delete note",
    backToNotes: "Back to notes",
    emptyTitle: "No notes yet",
    emptyHint: "Notes stay across days; pin the ones you keep coming back to",
    untitled: "Untitled note",
    editorPlaceholder: "Write a note… (paste or drop images)",
    titleLabel: "Note title",
    titlePlaceholder: "Add a title (optional; defaults to first line)",
    generateTitle: "Generate title with AI",
    generatingTitle: "Generating title…",
    titleAiUnavailable: "Configure a service or local model in Settings → AI services first",
  },
  inProgress: "In progress",
  inProgressElapsed: (elapsed) => `In progress · ${elapsed}`,
  todayDone: (done, total) => `${done} of ${total} done today`,
  clearDone: (count) => (count > 0 ? `Clear done (${count})` : "Clear done"),
  confirmClearDone: (count) => (count > 0 ? `Confirm clear (${count})` : "Confirm clear"),
  doneSection: (count) => `Done ${count}`,
  projectFilter: "Filter by project",
  allProjects: "All",
  noProject: "Inbox",
  projectHint: "Start with #name and a space to put it in a project, such as \"#thesis Write the intro\"; a new name makes a new project",
  newProject: "New project",
  newProjectPlaceholder: "Project name, Enter to save",
  addToProject: (project) => `New tasks go to ${project}`,
  projectCount: (project, open) => `${project}, ${open} open`,
  pinProject: (project) => `Pin project ${project}`,
  unpinProject: (project) => `Unpin project ${project}`,
  moveProjectUp: (project) => `Move project ${project} up`,
  moveProjectDown: (project) => `Move project ${project} down`,
  renameProject: (project) => `Rename project ${project}`,
  renameProjectPlaceholder: "Project name, Enter to save",
  subtaskProgress: (done, total) => `${done} of ${total} subtasks done`,
  hasNote: "Has note",
  hasImages: (count) => (count > 1 ? `${count} images` : "Has image"),
  noteImagePin: "Pin it on screen",
  noteImageGone: "This screenshot was deleted",
  removeNoteImage: "Remove this image",
  imageLabel: "Screenshot",
  imageTaskFallback: "Image task",
  attachImage: "Upload or paste image (reads text)",
  attachNoteImage: "Attach note image",
  readingImageText: "Reading text…",
  splitImagesToTasks: (count) => `Split into ${count} tasks`,
  imageUnsupported: "Only PNG, JPEG, WebP, GIF or BMP images are supported",
  imageTooLarge: "Image is over 25 MB; crop it first",
  imageCorrupt: "Could not read this image; it may be damaged or too large",
  sort: {
    manual: "Sort: Manual order",
    priority: "Sort: By priority",
    createdDesc: "Sort: Newest first",
  },
  sortShort: {
    manual: "Manual",
    priority: "Priority",
    createdDesc: "Newest",
  },
  doneDisplay: {
    fold: "Completed: Fold at bottom",
    inline: "Completed: Keep in place",
    hide: "Completed: Hide",
  },
  doneDisplayShort: {
    fold: "Fold",
    inline: "Inline",
    hide: "Hide",
  },
  viewMenu: {
    label: "Sort and display",
    sortGroup: "Sort",
    doneGroup: "Completed tasks",
    subtasksGroup: "Subtasks",
    expandSubtasks: "Expand subtasks by default",
    expandSubtasksShort: "Subtasks open",
  },
  addSubtaskPlaceholder: "Add a step, press Enter",
  itemNotePlaceholder: "Add a short note…",
  itemNoteLabel: "Task note",
  tags: {
    menu: (title) => `Priority, color and repeat of ${title}`,
    groups: { deadline: "Deadline", time: "Time", priority: "Priority", color: "Color", recurrence: "Repeat" },
    priority: { high: "High priority", medium: "Medium priority", low: "Low priority" },
    noPriority: "No priority",
    color: { red: "Red", orange: "Orange", yellow: "Yellow", green: "Green", blue: "Blue", purple: "Purple" },
    noColor: "No color",
    recurrence: { daily: "Repeat daily", workdays: "Repeat on workdays", weekly: "Repeat weekly", monthly: "Repeat monthly", yearly: "Repeat yearly", lunarYearly: "Repeat yearly (lunar)" },
    recurrenceEvery: {
      daily: (n) => `Repeat every ${n} days`,
      workdays: (n) => `Repeat every ${n} workdays`,
      weekly: (n) => `Repeat every ${n} weeks`,
      monthly: (n) => `Repeat every ${n} months`,
      yearly: (n) => `Repeat every ${n} years`,
      lunarYearly: (n) => `Repeat every ${n} years (lunar)`,
    },
    weekdaysShort: ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"],
    weekdaysLabel: EN_WEEKDAYS_LABEL,
    monthsShort: EN_MONTHS_SHORT,
    lunarMonths: ["M1", "M2", "M3", "M4", "M5", "M6", "M7", "M8", "M9", "M10", "M11", "M12"],
    lunarDayLabel: (day) => String(day),
    monthDayLabel: (day) => ordinalEn(day),
    recurrenceOnWeekdays: (weekdays, n) => {
      const names = weekdays.map((day) => EN_WEEKDAYS_LABEL[day - 1]).filter(Boolean).join(", ");
      return n > 1 ? `Repeat every ${n} weeks on ${names}` : `Repeat weekly on ${names}`;
    },
    recurrenceOnMonthDay: (day, n) => (n > 1 ? `Repeat every ${n} months on the ${ordinalEn(day)}` : `Repeat monthly on the ${ordinalEn(day)}`),
    recurrenceOnYearDate: (month, day, n) => (n > 1 ? `Repeat every ${n} years on ${EN_MONTHS_SHORT[month - 1]} ${day}` : `Repeat yearly on ${EN_MONTHS_SHORT[month - 1]} ${day}`),
    recurrenceOnLunarDate: (month, day, n) => (n > 1 ? `Repeat every ${n} years (lunar ${month}/${day})` : `Repeat yearly (lunar ${month}/${day})`),
    recurrenceSchedule: "Schedule & time…",
    changeRecurrenceSchedule: (summary) => `Schedule (${summary})…`,
    recurrenceAnchorSummary: {
      weekdays: (weekdays) => {
        const shown = weekdays.slice(0, 2).map((day) => EN_WEEKDAYS_LABEL[day - 1]).filter(Boolean).join(", ");
        return weekdays.length > 2 ? `${shown} +${weekdays.length - 2}` : shown;
      },
      monthDay: (day) => ordinalEn(day),
      yearDate: (month, day) => `${EN_MONTHS_SHORT[month - 1]} ${day}`,
      lunarDate: (month, day) => `Lunar ${month}/${day}`,
    },
    scheduleOptionalTimeLabel: "Reminder time (optional)",
    noTimeChip: "None",
    recurrenceCount: "Repeat count…",
    changeRecurrenceCount: (count) => `Repeat count (${count} left)…`,
    unlimitedRecurrence: "Unlimited",
    recurrenceTimes: (count) => `${count}×`,
    customRecurrenceCount: "Custom repeat count",
    noRecurrence: "Do not repeat",
    hoverColor: (colorName) => `Color: ${colorName}`,
    hoverTime: (time) => `Time: ${time}`,
    hoverDeadline: (date) => `Deadline: ${date}`,
    deadline: "Deadline…",
    changeDeadline: (date) => `Change deadline (${date})`,
    clearDeadline: "Clear deadline",
    time: "Set a time…",
    changeTime: (time) => `Change time (${time})`,
    clearTime: "Clear time",
    customTime: "Custom time",
    setTime: "Set",
    dueToday: "Due today",
    dueTomorrow: "Due tomorrow",
    dueOn: (dateText) => `Due ${dateText}`,
    overdue: (days) => `${days}d overdue`,
    carriedDays: (days) => `Carried ${days}d`,
    dueTitle: "High-priority task due today",
    dueTitleAny: "Scheduled task due today",
  },
  reminders: {
    ahead: (minutes) => `In ${minutes} min`,
    dueNow: "Due now",
    overdueMinutes: (minutes) => `${minutes} min overdue`,
    wrapUp: (openCount) => (openCount === 1 ? "1 task still open today" : `${openCount} tasks still open today`),
    deadlineToday: "Task due today",
    deadlineTomorrow: "Task due tomorrow",
    deadlineApproaching: (days) => `Task due in ${days} days`,
    deadlineOverdue: (days) => `Task ${days}d overdue`,
    badgeApproaching: (minutes) => `in ${minutes}m`,
    badgeDue: "Due",
    badgeOverdue: (minutes) => `+${minutes}m`,
  },
  weekSummary: {
    label: "This week",
    done: "done this week",
    doneWithFocus: (focus) => `done this week · ${focus} focused`,
    duration: shortDuration,
    dayDone: (weekday, count) => `${weekday}: ${count} done`,
    projectsLabel: "Projects with the most focus time this week",
  },
};
