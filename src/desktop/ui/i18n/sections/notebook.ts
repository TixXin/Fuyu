export type NotebookText = {
  sectionLabel: string;
  addTaskHint: string;
  dailyNoteLabel: string;
  dataNotice: {
    migrationFailed: string;
    reimported: string;
    startedEmpty: string;
    restoredBackup: (at: string | null) => string;
    restoredMissing: (at: string | null) => string;
    restoredOld: (day: string | null) => string;
    keptFile: (path: string) => string;
    noteFull: (title: string) => string;
    todoGone: (title: string) => string;
    lostText: (lost: string) => string;
    lostImages: (count: number, paths: string) => string;
  };
  dismissNotice: string;
  pickDate: string;
  dateToday: string;
  dateTomorrow: string;
  dateNextMonday: string;
  previousMonth: string;
  nextMonth: string;
  pastDay: string;
  noScheduled: string;
  deleteScheduled: (title: string) => string;
  confirmDeleteScheduled: (title: string) => string;
};

export const zhCN: NotebookText = {
  sectionLabel: "任务清单",
  addTaskHint: "添加任务，按回车保存",
  dailyNoteLabel: "每日笔记",
  dataNotice: {
    migrationFailed: "待办数据迁移失败，已继续使用原数据。下次启动会再试。",
    reimported: "检测到旧版本修改过待办，已按旧版本的数据重新导入，之前的数据已备份在应用数据目录。",
    startedEmpty: "待办文件损坏，也没有备份，只能从空列表开始。",
    restoredBackup: (at) => `待办文件损坏，已恢复到${at ? ` ${at} 的` : "上一份"}备份。`,
    restoredMissing: (at) => `没有找到待办文件，已恢复到${at ? ` ${at} 的` : "上一份"}备份。`,
    restoredOld: (day) => `待办文件损坏，也没有备份，已改用旧版本${day ? `在 ${day} ` : ""}留下的数据，之后的待办可能不在里面。`,
    keptFile: (path) => `损坏的文件留在：${path}`,
    noteFull: (title) => `「${title}」放不下了。`,
    todoGone: (title) => `「${title}」已经被删掉或移走。`,
    lostText: (lost) => `这些字没有存进去：${lost}`,
    lostImages: (count, paths) => `有 ${count} 张图片没有放进去，文件还在：${paths}`,
  },
  dismissNotice: "知道了",
  pickDate: "选择日期",
  dateToday: "今天",
  dateTomorrow: "明天",
  dateNextMonday: "下周一",
  previousMonth: "上个月",
  nextMonth: "下个月",
  pastDay: "已经过去，不能选",
  noScheduled: "暂无后续安排",
  deleteScheduled: (title) => `删除已安排待办：${title}`,
  confirmDeleteScheduled: (title) => `确认删除已安排待办：${title}`,
};

export const en: NotebookText = {
  sectionLabel: "Tasks",
  addTaskHint: "Add a task, press Enter to save",
  dailyNoteLabel: "Daily note",
  dataNotice: {
    migrationFailed: "Could not move the todos to the new storage; still using the old data. It will try again next start.",
    reimported: "An older version changed the todos, so its data was imported again. The previous data is backed up in the app data folder.",
    startedEmpty: "The todo file was damaged and there was no backup, so the list starts empty.",
    restoredBackup: (at) => `The todo file was damaged. Your todos were restored from ${at ? `the backup of ${at}` : "the last backup"}.`,
    restoredMissing: (at) => `The todo file was missing. Your todos were restored from ${at ? `the backup of ${at}` : "the last backup"}.`,
    restoredOld: (day) => `The todo file was damaged and there was no backup, so data left by an older version${day ? ` on ${day}` : ""} is used. Later todos may be missing.`,
    keptFile: (path) => ` The damaged file is kept at: ${path}`,
    noteFull: (title) => `“${title}” has no room left.`,
    todoGone: (title) => `“${title}” was deleted or moved.`,
    lostText: (lost) => `This text was not saved: ${lost}`,
    lostImages: (count, paths) => `${count === 1 ? "1 image was" : `${count} images were`} left out. Still on this computer at: ${paths}`,
  },
  dismissNotice: "Dismiss",
  pickDate: "Pick a date",
  dateToday: "Today",
  dateTomorrow: "Tomorrow",
  dateNextMonday: "Next Mon",
  previousMonth: "Previous month",
  nextMonth: "Next month",
  pastDay: "Already passed",
  noScheduled: "Nothing scheduled for later",
  deleteScheduled: (title) => `Delete scheduled task: ${title}`,
  confirmDeleteScheduled: (title) => `Confirm delete scheduled task: ${title}`,
};
