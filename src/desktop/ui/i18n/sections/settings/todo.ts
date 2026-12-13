import type {
  TodoDeadlineReminder,
  TodoDefaultPriority,
  TodoDoneDisplay,
  TodoDueReminderScope,
  TodoInsertPosition,
  TodoReminderAlertLevel,
  TodoSortBy,
} from "../../../features/todos/todoPrefs";

export type SettingsTodoText = {
  title: string;
  displayGroup: string;
  showElapsed: string;
  showElapsedHint: string;
  showCarriedDays: string;
  showCarriedDaysHint: string;
  sortBy: string;
  sortOptions: Record<TodoSortBy, string>;
  inputGroup: string;
  inlineSyntax: string;
  inlineSyntaxHint: string;
  insertPosition: string;
  insertOptions: Record<TodoInsertPosition, string>;
  defaultProject: string;
  defaultProjectHint: string;
  defaultProjectInbox: string;
  defaultPriority: string;
  defaultPriorityHint: string;
  defaultPriorityOptions: Record<TodoDefaultPriority, string>;
  focusGroup: string;
  focusTimer: string;
  focusTimerHint: string;
  focusTimerPluginOffHint: string;
  focusTimerPluginOff: string;
  enableTimerPlugin: string;
  focusTimerMinutes: string;
  reminderGroup: string;
  alertLevelsGroup: string;
  wrapUpGroup: string;
  soundGroup: string;
  timedReminder: string;
  timedReminderHint: string;
  timedReminderLead: string;
  timedReminderLeadOnTime: string;
  timedReminderLeadMinutes: (minutes: number) => string;
  timedApproaching: string;
  timedApproachingMinutes: (minutes: number) => string;
  timedOverdue: string;
  timedOverdueMinutes: (minutes: number) => string;
  dueReminderScope: string;
  dueReminderScopeHint: string;
  dueReminderScopeOptions: Record<TodoDueReminderScope, string>;
  deadlineReminder: string;
  deadlineReminderHint: string;
  deadlineReminderOptions: Record<TodoDeadlineReminder, string>;
  deadlineApproaching: string;
  deadlineApproachingDays: (days: number) => string;
  deadlineOverdue: string;
  deadlineOverdueDays: (days: number) => string;
  approachingAlert: string;
  approachingAlertHint: string;
  dueAlert: string;
  dueAlertHint: string;
  overdueAlert: string;
  overdueAlertHint: string;
  alertLevelOptions: Record<TodoReminderAlertLevel, string>;
  wrapUpReminder: string;
  wrapUpReminderHint: string;
  wrapUpReminderTime: string;
  autoCompleteFromSubtasks: string;
  autoCompleteFromSubtasksHint: string;
  rolloverGroup: string;
  markdownGroup: string;
  archiveGroup: string;
  completionSound: string;
  dayStartHour: string;
  dayStartHourHint: string;
  dayStartMidnight: string;
  doneDisplay: string;
  doneDisplayOptions: Record<TodoDoneDisplay, string>;
  expandSubtasksByDefault: string;
  expandSubtasksByDefaultHint: string;
  markdownMeta: string;
  markdownMetaOptions: { project: string; priority: string; subtasks: string; note: string; elapsed: string };
  archiveRetention: string;
  archiveRetentionHint: string;
  archiveRetentionOptions: { forever: string; days90: string; days180: string; days365: string };
  showWeekSummary: string;
  showWeekSummaryHint: string;
  carryOverIncomplete: string;
  recurrenceHolidayAware: string;
  recurrenceHolidayAwareHint: string;
  noteTemplate: string;
  noteTemplateHint: string;
  noteTemplatePlaceholder: string;
  enableReorder: string;
  rotateTodos: string;
  rotationSeconds: string;
  projects: string;
  projectsHint: string;
  projectsNote: string;
  projectsEmpty: string;
  newProject: string;
  addProject: string;
  projectName: (name: string) => string;
  pinProject: (name: string) => string;
  unpinProject: (name: string) => string;
  moveUp: (name: string) => string;
  moveDown: (name: string) => string;
  removeProject: (name: string) => string;
};

export const zhCN: SettingsTodoText = {
  title: "任务",
  displayGroup: "岛上显示与排序",
  showElapsed: "显示进行中已用时长",
  showElapsedHint: "在待办列表和收起的岛上显示已开始时长，例如 18m。",
  showCarriedDays: "显示已顺延天数",
  showCarriedDaysHint: "顺延超过 1 天的待办在行尾标出来，例如「已顺延 3 天」。",
  sortBy: "列表排序方式",
  sortOptions: {
    manual: "手动顺序",
    priority: "优先级优先（高 → 低）",
    createdDesc: "创建时间（新 → 旧）",
  },
  inputGroup: "快速添加",
  inlineSyntax: "认出 #项目、@明天 这类写法",
  inlineSyntaxHint: "回车添加时，把 #项目、!1–!3（或 p1–p3，表示优先级）、@明天 / @下周一 / @12-25 变成项目、优先级和日期，再从文字里去掉。",
  insertPosition: "新建待办插入位置",
  insertOptions: {
    bottom: "列表底部",
    top: "列表顶部",
  },
  defaultProject: "新待办默认进哪个项目",
  defaultProjectHint: "在「全部」下新建的待办进这个项目。筛选了某个项目时进那个项目，开头写 #名字 的以写的为准。",
  defaultProjectInbox: "临时",
  defaultPriority: "新待办默认优先级",
  defaultPriorityHint: "待办里写了 !1–!3 的以写的为准。",
  defaultPriorityOptions: {
    none: "无",
    low: "低",
    medium: "中",
    high: "高",
  },
  focusGroup: "专注与子任务",
  reminderGroup: "到点和到期",
  alertLevelsGroup: "什么时候提醒、怎么提醒",
  wrapUpGroup: "每天收尾",
  soundGroup: "声音",
  focusTimer: "开始任务时启动专注倒计时",
  focusTimerHint: "点击待办的「开始」时自动拉起倒计时，到点后自动累加到该待办的专注时长。",
  focusTimerPluginOffHint: "内置「计时器」插件当前未开启，启用后即可联动专注倒计时与准点提醒。",
  focusTimerPluginOff: "需要启用内置「计时器」插件才能启动专注倒计时与岛上提醒。",
  enableTimerPlugin: "启用计时器",
  focusTimerMinutes: "专注时长（分钟）",
  timedReminder: "写了几点的待办，到点提醒",
  timedReminderHint: "待办开头写了时间（比如「15:00 回电话」）的，快到、到点和过点还没做完时提醒。",
  timedReminderLead: "提前提醒",
  timedReminderLeadOnTime: "准点",
  timedReminderLeadMinutes: (minutes) => `提前 ${minutes} 分钟`,
  timedApproaching: "写了几点的待办，提前多久",
  timedApproachingMinutes: (minutes) => `提前 ${minutes} 分钟`,
  timedOverdue: "写了几点的待办，过点多久",
  timedOverdueMinutes: (minutes) => `过点 ${minutes} 分钟`,
  dueReminderScope: "到期提醒哪些待办",
  dueReminderScopeHint: "已安排的待办到了那天、并进今天的列表时，在岛上提醒一次。",
  dueReminderScopeOptions: {
    off: "不提醒",
    high: "只高优先级",
    highMedium: "高和中优先级",
    all: "全部",
  },
  deadlineReminder: "截止日提醒",
  deadlineReminderHint: "设了截止日还没做完的待办，快到、当天和过了都提醒。",
  deadlineReminderOptions: {
    off: "不提醒",
    sameDay: "当天",
    dayBefore: "前一天",
  },
  deadlineApproaching: "截止日，提前多久",
  deadlineApproachingDays: (days) => `提前 ${days} 天`,
  deadlineOverdue: "截止日，过期多久",
  deadlineOverdueDays: (days) => `过期 ${days} 天`,
  approachingAlert: "快到的时候",
  approachingAlertHint: "离写的时间或截止日还有这么久时提醒。",
  dueAlert: "到点或到期当天",
  dueAlertHint: "到了写的时间，或到了截止日那天。",
  overdueAlert: "过了还没做完",
  overdueAlertHint: "过了写的时间或截止日这么久、还没做完时再提醒。",
  alertLevelOptions: {
    off: "不提醒",
    weak: "只在岛上变色",
    strong: "弹出来",
  },
  wrapUpReminder: "每天收尾提醒",
  wrapUpReminderHint: "到点还有没做完的待办时，在岛上提醒一次。都做完了不提醒。",
  wrapUpReminderTime: "提醒时间",
  autoCompleteFromSubtasks: "子任务全部勾选后自动完成主待办",
  autoCompleteFromSubtasksHint: "当至少有一项子步骤且最后一项被勾选完成时，自动将主待办标记为已完成。",
  rolloverGroup: "跨天",
  markdownGroup: "Markdown",
  archiveGroup: "归档",
  completionSound: "勾选完成时播放轻音效",
  dayStartHour: "新一天开始时间",
  dayStartHourHint: "到这个时间才把前一天归档并开启新清单，避免熬夜过零点提前翻篇。",
  dayStartMidnight: "00:00（午夜）",
  doneDisplay: "已完成任务显示方式",
  doneDisplayOptions: {
    fold: "收起在底部折叠栏",
    inline: "保持原位划掉",
    hide: "从今日列表隐藏",
  },
  expandSubtasksByDefault: "默认展开子任务",
  expandSubtasksByDefaultHint: "有子任务的未完成待办在列表里默认展开，仍可随时单独折叠。",
  markdownMeta: "Markdown 导出附带信息",
  markdownMetaOptions: {
    project: "项目名",
    priority: "优先级标记",
    subtasks: "子任务",
    note: "备注",
    elapsed: "已用时长",
  },
  archiveRetention: "应用内归档保留时长",
  archiveRetentionHint: "只裁剪应用内归档列表，不会删除已保存到文件夹的 Markdown 文件。",
  archiveRetentionOptions: {
    forever: "永久保留",
    days90: "90 天",
    days180: "180 天",
    days365: "1 年",
  },
  showWeekSummary: "归档页显示本周小结",
  showWeekSummaryHint: "归档页最上面的一张卡：本周完成几件、每天一根小柱、专注时长最多的项目。",
  carryOverIncomplete: "自动将未完成任务写入下一天",
  recurrenceHolidayAware: "「工作日」重复按调休算",
  recurrenceHolidayAwareHint: "补班日照常出现，法定假日不出现。要日历里有节假日数据；关掉后只按周一到周五算。",
  noteTemplate: "每日笔记的开头",
  noteTemplateHint: "新的一天开始时先填进每日笔记，从下一个新的一天起生效。只有这段、没写别的内容的笔记不会存成文件。",
  noteTemplatePlaceholder: "例如：今天最重要的三件事",
  enableReorder: "允许拖动调整任务顺序",
  rotateTodos: "多任务流动",
  rotationSeconds: "每个任务停留时间（秒）",
  projects: "项目",
  projectsHint: "待办页的筛选条和新建待办时可选这些项目，没选项目的待办归「临时」。改名会连同计划中和历史归档里的待办一起改；删除项目不动历史归档。",
  projectsNote: "改名会重写已保存的每日 Markdown；删除后它的待办归到「临时」。",
  projectsEmpty: "还没有项目。在下面输入名字，或在待办页点筛选条上的 +。",
  newProject: "新项目名，回车添加",
  addProject: "添加",
  projectName: (name) => `项目「${name}」的名字`,
  pinProject: (name) => `置顶「${name}」`,
  unpinProject: (name) => `取消置顶「${name}」`,
  moveUp: (name) => `上移「${name}」`,
  moveDown: (name) => `下移「${name}」`,
  removeProject: (name) => `删除项目「${name}」`,
};

export const en: SettingsTodoText = {
  title: "Tasks",
  displayGroup: "Island display & sorting",
  showElapsed: "Show elapsed time while in progress",
  showElapsedHint: "Displays how long an active task has been running on its row and the collapsed bar.",
  showCarriedDays: "Show carried-over days",
  showCarriedDaysHint: "Shows a subtle badge (for example, Carried 3d) on tasks carried over for more than one day.",
  sortBy: "Task sort order",
  sortOptions: {
    manual: "Manual order",
    priority: "Priority (high to low)",
    createdDesc: "Created time (newest first)",
  },
  inputGroup: "Quick add",
  inlineSyntax: "Read #project and @tomorrow",
  inlineSyntaxHint: "Extracts and strips #project, !1–!3 (or p1–p3) priority and @tomorrow or @MM-DD dates on Enter.",
  insertPosition: "Insert new tasks at",
  insertOptions: {
    bottom: "Bottom",
    top: "Top",
  },
  defaultProject: "Default project for new tasks",
  defaultProjectHint: "Tasks added under All go to this project. With a project filter on they go to that project, and a leading #name always wins.",
  defaultProjectInbox: "Inbox",
  defaultPriority: "Default priority for new tasks",
  defaultPriorityHint: "An inline !1–!3 always wins.",
  defaultPriorityOptions: {
    none: "None",
    low: "Low",
    medium: "Medium",
    high: "High",
  },
  focusGroup: "Focus & subtasks",
  reminderGroup: "Timed and due",
  alertLevelsGroup: "When and how to remind",
  wrapUpGroup: "End of day",
  soundGroup: "Sound",
  focusTimer: "Start focus timer when starting a task",
  focusTimerHint: "Starts a countdown via the built-in timer when you click Start on a task, and credits focus minutes when due.",
  focusTimerPluginOffHint: "The built-in Timer plugin is currently off; enable it to use focus countdowns and timed reminders.",
  focusTimerPluginOff: "Enable the built-in Timer plugin to run focus timers and island reminders.",
  enableTimerPlugin: "Enable Timer",
  focusTimerMinutes: "Focus duration (minutes)",
  timedReminder: "Remind for to-dos with a time",
  timedReminderHint: "For to-dos that start with a time, such as “15:00 call back”: reminds before, at and after that time while they are open.",
  timedReminderLead: "Remind ahead",
  timedReminderLeadOnTime: "On time",
  timedReminderLeadMinutes: (minutes) => `${minutes} min before`,
  timedApproaching: "To-dos with a time: how long before",
  timedApproachingMinutes: (minutes) => `${minutes} min before`,
  timedOverdue: "To-dos with a time: how long after",
  timedOverdueMinutes: (minutes) => `${minutes} min after`,
  dueReminderScope: "Remind when scheduled tasks are due",
  dueReminderScopeHint: "Shows one island reminder when a scheduled task reaches its day and joins today's list.",
  dueReminderScopeOptions: {
    off: "Never",
    high: "High priority only",
    highMedium: "High and medium",
    all: "All",
  },
  deadlineReminder: "Deadline reminder",
  deadlineReminderHint: "Enables approaching, due-day, and overdue reminders for unfinished tasks with a deadline.",
  deadlineReminderOptions: {
    off: "Never",
    sameDay: "On the day",
    dayBefore: "Day before",
  },
  deadlineApproaching: "Deadlines: how long before",
  deadlineApproachingDays: (days) => (days === 1 ? "1 day before" : `${days} days before`),
  deadlineOverdue: "Deadlines: how long after",
  deadlineOverdueDays: (days) => (days === 1 ? "1 day overdue" : `${days} days overdue`),
  approachingAlert: "Coming up",
  approachingAlertHint: "Reminds this long before the time or deadline.",
  dueAlert: "On time or on the day",
  dueAlertHint: "At the time you wrote, or on the deadline day.",
  overdueAlert: "Past due",
  overdueAlertHint: "Reminds again this long after, while it is still open.",
  alertLevelOptions: {
    off: "Off",
    weak: "Highlight on the island",
    strong: "Pop up",
  },
  wrapUpReminder: "End-of-day reminder",
  wrapUpReminderHint: "Shows one island reminder at the set time if tasks are still open. Stays quiet when everything is done.",
  wrapUpReminderTime: "Remind at",
  autoCompleteFromSubtasks: "Complete main task when all subtasks are checked",
  autoCompleteFromSubtasksHint: "Automatically marks the parent task done once its last remaining subtask is checked off.",
  rolloverGroup: "Day change",
  markdownGroup: "Markdown",
  archiveGroup: "Archive",
  completionSound: "Play subtle sound on completion",
  dayStartHour: "New day starts at",
  dayStartHourHint: "Waits until this hour before archiving yesterday's list, so late-night work stays on today.",
  dayStartMidnight: "00:00 (midnight)",
  doneDisplay: "Completed tasks",
  doneDisplayOptions: {
    fold: "Folded at bottom",
    inline: "Crossed out in place",
    hide: "Hide from today's list",
  },
  expandSubtasksByDefault: "Expand subtasks by default",
  expandSubtasksByDefaultHint: "Open tasks with subtasks start expanded in the list; you can still collapse any task manually.",
  markdownMeta: "Include in Markdown export",
  markdownMetaOptions: {
    project: "Project",
    priority: "Priority",
    subtasks: "Subtasks",
    note: "Notes",
    elapsed: "Elapsed time",
  },
  archiveRetention: "Keep in-app archives for",
  archiveRetentionHint: "Trims older entries in the app's archive list without deleting saved Markdown files.",
  archiveRetentionOptions: {
    forever: "Forever",
    days90: "90 days",
    days180: "180 days",
    days365: "1 year",
  },
  showWeekSummary: "Show the week summary on the archive page",
  showWeekSummaryHint: "A card at the top of the archive: tasks done this week, a bar per day and the projects with the most focus time.",
  carryOverIncomplete: "Carry unfinished tasks to next day",
  recurrenceHolidayAware: "Weekday repeats follow public holidays",
  recurrenceHolidayAwareHint: "Shows up on make-up workdays and skips public holidays. Needs holiday data in the calendar; when off, only Monday to Friday counts.",
  noteTemplate: "Daily note starter",
  noteTemplateHint: "Fills the daily note when a new day starts, from the next new day on. A note with only this text is not saved as a file.",
  noteTemplatePlaceholder: "For example: the three things that matter most today",
  enableReorder: "Drag to reorder tasks",
  rotateTodos: "Rotate through pending tasks",
  rotationSeconds: "Time per task (seconds)",
  projects: "Projects",
  projectsHint: "The todo page's filter and new tasks offer these projects; a task without one is in the Inbox. Renaming one renames it in planned tasks and the archive too; removing one leaves the archive as it was.",
  projectsNote: "Renaming rewrites saved daily Markdown; removing one moves its tasks to the Inbox.",
  projectsEmpty: "No projects yet. Type a name below, or press + on the todo page's filter.",
  newProject: "New project name, Enter to add",
  addProject: "Add",
  projectName: (name) => `Name of ${name}`,
  pinProject: (name) => `Pin ${name}`,
  unpinProject: (name) => `Unpin ${name}`,
  moveUp: (name) => `Move ${name} up`,
  moveDown: (name) => `Move ${name} down`,
  removeProject: (name) => `Remove ${name}`,
};
