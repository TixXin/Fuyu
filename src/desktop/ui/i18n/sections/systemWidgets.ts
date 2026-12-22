export type SystemWidgetsText = {
  launcherHint: (name: string) => string;
  addApp: string;
  pickApp: string;
  appFilter: string;
  doneEditing: string;
  removeApp: (name: string) => string;
  restoreApp: (name: string) => string;
  editHint: string;
  editLauncher: string;
  brightnessHint: (percent: number) => string;
  brightnessFixed: (percent: number) => string;
  brightnessMissing: { windows: string; mac: string };
  battery: {
    duration: (minutes: number) => string;
    remaining: (time: string) => string;
    fullIn: (time: string) => string;
    health: (percent: number) => string;
    designCapacity: (wh: string) => string;
    curveLabel: string;
    curveHint: string;
    curvePoint: (clock: string, level: number, pluggedIn: boolean) => string;
    collapsedMode: string;
    collapsedModeHint: string;
    collapsedModes: { percent: string; time: string };
    showCurve: string;
    showCurveHint: string;
  };
  clock: {
    format: string;
    formatHint: string;
    formats: { system: string; "24h": string; "12h": string };
    periodSize: string;
    periodSizeHint: string;
    periodSizes: { same: string; medium: string; small: string };
    showSeconds: string;
    showSecondsHint: string;
    dateMode: string;
    dateModeHint: string;
    dateModes: { none: string; short: string; weekday: string; dateWeekday: string };
    clickAction: string;
    clickActionHint: string;
    clickActions: { calendar: string; none: string };
  };
  memoryTop: {
    openHint: string;
    title: string;
    back: string;
    refresh: string;
    empty: string;
    loading: string;
    trimAll: string;
    trimOne: string;
    confirmAll: string;
    confirmOne: (name: string) => string;
    confirm: string;
    cancel: string;
    trimming: string;
    freed: (size: string, count: number) => string;
    compact: string;
    protectedLabels: Record<"selfApp" | "system" | "fullscreen" | "foreground", string>;
    selfName: string;
    selfHint: string;
  };
};

export const zhCN: SystemWidgetsText = {
  launcherHint: (name) => `${name}（右键编辑）`,
  addApp: "添加应用",
  pickApp: "选择要添加的应用",
  appFilter: "应用程序",
  doneEditing: "完成",
  removeApp: (name) => `移除 ${name}`,
  restoreApp: (name) => `加回 ${name}`,
  editHint: "拖动排序，点 × 移除，点 + 添加应用",
  editLauncher: "编辑快捷启动（也可以右键）",
  brightnessHint: (percent) => `亮度 ${percent}%`,
  brightnessFixed: (percent) => `亮度 ${percent}%：这块屏幕的亮度只能看，不能在这里调`,
  brightnessMissing: { windows: "读不到屏幕亮度：外接显示器要在显示器自己的菜单里打开 DDC/CI", mac: "读不到屏幕亮度：Mac 上只能调内建屏，外接显示器不支持" },
  battery: {
    duration: (minutes) => {
      const total = Math.max(1, Math.round(minutes));
      const h = Math.floor(total / 60);
      const m = total % 60;
      if (h === 0) return `${m} 分钟`;
      return m === 0 ? `${h} 小时` : `${h} 小时 ${m} 分`;
    },
    remaining: (time) => `约剩 ${time}`,
    fullIn: (time) => `约 ${time} 充满`,
    health: (percent) => `健康度 ${percent}%`,
    designCapacity: (wh) => `设计容量 ${wh}`,
    curveLabel: "近期电量曲线（可用左右方向键查看采样点）",
    curveHint: "悬停查看",
    curvePoint: (clock, level, pluggedIn) => `${clock} · ${level}% · ${pluggedIn ? "接电" : "电池"}`,
    collapsedMode: "收起的岛电池显示",
    collapsedModeHint: "选择在收起的岛电池芯片上显示电量百分比还是剩余/充满时间（读不到估时时自动退回百分比）。",
    collapsedModes: { percent: "电量百分比", time: "剩余 / 充满时间" },
    showCurve: "显示电量曲线",
    showCurveHint: "在中等尺寸电池组件底部显示最近一段时间的电量变化曲线，可悬停或用方向键查看采样点。",
  },
  clock: {
    format: "时间格式",
    formatHint: "控制收起的岛内置时钟使用 24 小时制、12 小时制或跟随系统。",
    formats: { system: "跟随系统", "24h": "24 小时", "12h": "12 小时" },
    periodSize: "上午/下午字号",
    periodSizeHint: "12 小时制时「上午」「下午」（AM/PM）相对时间数字的大小，换了字体后两者不协调时调小一些。",
    periodSizes: { same: "和数字一样", medium: "小一点", small: "更小" },
    showSeconds: "显示秒",
    showSecondsHint: "关掉时每整分钟刷新一次，更省电。",
    dateMode: "附带日期",
    dateModeHint: "在时间左侧附带显示月日或星期。",
    dateModes: { none: "不显示", short: "月/日", weekday: "星期", dateWeekday: "月/日 星期" },
    clickAction: "点击时钟",
    clickActionHint: "点收起的岛上的时钟时打开日历页，或与点岛空白处一致。",
    clickActions: { calendar: "打开日历", none: "展开岛屿" },
  },
  memoryTop: {
    openHint: "查看高内存进程 Top 5",
    title: "高内存 Top 5",
    back: "返回",
    refresh: "刷新",
    empty: "暂时读不到进程内存",
    loading: "正在读取…",
    trimAll: "整理内存",
    trimOne: "释放",
    confirmAll: "整理后台进程内存？将跳过前台、全屏和系统进程",
    confirmOne: (name) => `释放 ${name} 的工作集内存？`,
    confirm: "确认",
    cancel: "取消",
    trimming: "整理中…",
    freed: (size, count) => `已释放 ${size}（${count} 个进程）`,
    compact: "后台内存已很紧凑",
    protectedLabels: { selfApp: "自身", system: "系统", fullscreen: "全屏", foreground: "前台" },
    selfName: "浮屿",
    selfHint: "浮屿自己的主程序、网页渲染和插件引擎，不含其他程序的同名进程",
  },
};

export const en: SystemWidgetsText = {
  launcherHint: (name) => `${name} (right-click to edit)`,
  addApp: "Add an app",
  pickApp: "Choose an app to add",
  appFilter: "Applications",
  doneEditing: "Done",
  removeApp: (name) => `Remove ${name}`,
  restoreApp: (name) => `Add ${name} back`,
  editHint: "Drag to reorder, × to remove, + to add an app",
  editLauncher: "Edit quick launch (or right-click)",
  brightnessHint: (percent) => `Brightness ${percent}%`,
  brightnessFixed: (percent) => `Brightness ${percent}%: this screen's brightness can be read but not changed here`,
  brightnessMissing: { windows: "Can't read the screen brightness. External monitors need DDC/CI turned on in the monitor's own menu", mac: "Can't read the screen brightness. On a Mac only the built-in screen can be adjusted" },
  battery: {
    duration: (minutes) => {
      const total = Math.max(1, Math.round(minutes));
      const h = Math.floor(total / 60);
      const m = total % 60;
      if (h === 0) return `${m}m`;
      return m === 0 ? `${h}h` : `${h}h ${m}m`;
    },
    remaining: (time) => `${time} left`,
    fullIn: (time) => `Full in ${time}`,
    health: (percent) => `Health ${percent}%`,
    designCapacity: (wh) => `Design capacity ${wh}`,
    curveLabel: "Recent battery curve (use Left/Right arrow keys to inspect samples)",
    curveHint: "Hover to inspect",
    curvePoint: (clock, level, pluggedIn) => `${clock} · ${level}% · ${pluggedIn ? "AC" : "Battery"}`,
    collapsedMode: "Collapsed battery display",
    collapsedModeHint: "Show either battery percentage or remaining / charge time in the collapsed chip (falls back to percentage when unavailable).",
    collapsedModes: { percent: "Percentage", time: "Time left" },
    showCurve: "Show battery curve",
    showCurveHint: "Display recent battery history at the bottom of the medium battery widget; hover or use arrow keys to inspect samples.",
  },
  clock: {
    format: "Time format",
    formatHint: "Choose 24-hour, 12-hour or system format for the built-in bar clock.",
    formats: { system: "System", "24h": "24-hour", "12h": "12-hour" },
    periodSize: "AM/PM size",
    periodSizeHint: "How large AM/PM looks next to the digits in 12-hour time; make it smaller if it looks off with your font.",
    periodSizes: { same: "Same as digits", medium: "Smaller", small: "Smallest" },
    showSeconds: "Show seconds",
    showSecondsHint: "When off, updates only on the minute to save power.",
    dateMode: "Show date",
    dateModeHint: "Optionally show the date or weekday before the time.",
    dateModes: { none: "Off", short: "MM/DD", weekday: "Weekday", dateWeekday: "Date & weekday" },
    clickAction: "On click",
    clickActionHint: "Open Calendar when clicking the clock, or expand the island as usual.",
    clickActions: { calendar: "Open calendar", none: "Expand island" },
  },
  memoryTop: {
    openHint: "View top 5 memory apps",
    title: "Top 5 memory",
    back: "Back",
    refresh: "Refresh",
    empty: "No process memory data",
    loading: "Reading…",
    trimAll: "Trim",
    trimOne: "Trim",
    confirmAll: "Trim background memory? Foreground, fullscreen, and system apps are skipped",
    confirmOne: (name) => `Trim working set for ${name}?`,
    confirm: "Confirm",
    cancel: "Cancel",
    trimming: "Trimming…",
    freed: (size, count) => `Freed ${size} (${count} procs)`,
    compact: "Memory already compact",
    protectedLabels: { selfApp: "Self", system: "System", fullscreen: "Fullscreen", foreground: "Active" },
    selfName: "Fuyu",
    selfHint: "Fuyu's own main program, web views and plugin engine, without same-named processes of other apps",
  },
};
