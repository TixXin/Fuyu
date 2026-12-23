export type FirstHintId = "agent" | "message" | "tuck" | "collapsedMenu" | "pageSwipe" | "expandShortcut" | "quietMode";

export type IslandText = {
  appName: string;
  homePage: string;
  focusing: (taskTitle: string) => string;
  pendingTodos: (count: number) => string;
  agentSession: (provider: string, title: string) => string;
  agentNeedsYou: (provider: string) => string;
  agentFailed: (provider: string) => string;
  lyricLine: (text: string) => string;
  nowPlaying: (text: string) => string;
  openMusic: string;
  collapse: string;
  collapseIsland: string;
  minimizeToTray: string;
  minimizeToMenuBar: string;
  tuckToTop: string;
  taskbarHandle: string;
  resetPosition: string;
  resetPositionLabel: string;
  arrangeItems: string;
  changeTheme: string;
  openSettings: string;
  resize: {
    menu: string;
    reset: string;
    done: string;
    keys: string;
    collapsedWidth: (extra: string) => string;
    notchWing: (wing: number) => string;
    detent: Record<"min" | "compact" | "default" | "wide" | "tall" | "max" | "plus60" | "plus120", string>;
    preset: Record<"compact" | "default" | "large", string>;
  };
  screenshot: string;
  editor: string;
  todoList: string;
  music: string;
  clipboardHistory: string;
  shelf: string;
  screenshots: string;
  timer: string;
  calendar: string;
  shelfCount: (count: number) => string;
  sideMore: (count: number) => string;
  overflowMore: (count: number) => string;
  overflowPanel: string;
  headerMore: (count: number) => string;
  headerMoreMenu: string;
  hoverPreview: string;
  hoverPreviewCard: {
    todaySummary: string;
    agentWaiting: (count: number) => string;
    agentRunning: (count: number) => string;
    agentActive: (count: number) => string;
    todoInProgress: (remaining: number) => string;
    todoRemaining: (count: number) => string;
    unreadCount: (count: number) => string;
    timerRunning: string;
    timerPaused: string;
    play: string;
    pause: string;
    nextTrack: string;
    open: string;
    prevCard: string;
    nextCard: string;
  };
  deviceInUse: Record<"camera" | "microphone", (apps: string) => string>;
  deviceAppSeparator: string;
  levelPopup: { volume: (percent: number) => string; brightness: (percent: number) => string; muted: string; mutedShort: string };
  deviceAlert: {
    connected: (name: string) => string;
    disconnected: (name: string) => string;
    batteryLow: (name: string) => string;
    charging: string;
    unplugged: string;
    battery: (percent: number) => string;
  };
  capsLock: {
    name: string;
    on: string;
    off: string;
    short: string;
    shortOff: string;
    password: string;
    passwordShort: string;
    numOn: string;
    numOff: string;
    numShort: string;
    numShortOff: string;
    badge: string;
    badgeClick: string;
  };
  shellOpen: {
    menuLabel: string;
    pickTitle: (count: number) => string;
    pickBody: (name: string, count: number) => string;
    saveToShelf: string;
    noHandlerTitle: string;
    noHandlerBody: (count: number) => string;
    unreadableTitle: string;
    unreadableBody: string;
    failedTitle: (handler: string) => string;
    failedBody: (reason: string) => string;
    dropTextTitle: string;
    dropUrlTitle: string;
    dropImageTitle: string;
    dropOpenTextActions: string;
    dropOpenAsk: string;
  };
  layoutEditor: string;
  firstHint: {
    tips: Record<FirstHintId, string>;
    connectTools: string;
    openSettings: string;
    turnOff: string;
    gotIt: string;
  };
  pluginLoading: string;
  pluginWindowWaiting: string;
  pluginWaiting: { title: (id: string) => string; body: (services: string) => string };
  v2Migration: {
    notice: (count: number) => string;
    viewGuide: string;
    gotIt: string;
  };
  pointerMonitor: {
    active: (names: string) => string;
    stopAria: string;
    openSettingsAria: string;
  };
  layerNotice: (shortcut: string | null) => string;
  spaceNotice: (desktop: number) => string;
  pageArrow: { previous: (page: string) => string; next: (page: string) => string };
  emptyGreeting: {
    senderName: string;
    helloTitle: string;
    helloBody: string;
    readyTitle: string;
    readyBody: string;
    openGuide: string;
    gotIt: string;
  };
  sideDock: {
    title: string;
    openAria: string;
    pinAria: string;
    closeAria: string;
    openSettingsAria: string;
    emptyHint: string;
    pageNames: {
      agents: string;
      qq: string;
      translation: string;
    };
  };
};

export const zhCN: IslandText = {
  appName: "Fuyu",
  homePage: "首页",
  focusing: (taskTitle) => `正在专注：${taskTitle}`,
  pendingTodos: (count) => `剩余${count}个待办`,
  agentSession: (provider, title) => `${provider} 正在处理：${title}`,
  agentNeedsYou: (provider) => `${provider} 等你确认`,
  agentFailed: (provider) => `${provider} 出错了`,
  lyricLine: (text) => `正在唱：${text}`,
  nowPlaying: (text) => `正在播放：${text}`,
  openMusic: "打开音乐控制",
  collapse: "收起",
  collapseIsland: "收起岛屿",
  minimizeToTray: "最小化到托盘",
  minimizeToMenuBar: "最小化到菜单栏",
  taskbarHandle: "拖动以在任务栏上移动",
  tuckToTop: "收起到屏幕顶部",
  resetPosition: "复位",
  resetPositionLabel: "回到主屏顶部居中",
  arrangeItems: "排列…",
  changeTheme: "换主题…",
  openSettings: "设置…",
  resize: {
    menu: "调整大小…",
    reset: "恢复默认尺寸",
    done: "完成",
    keys: "方向键微调",
    collapsedWidth: (extra) => `收起时宽度 ${extra}`,
    notchWing: (wing) => `两侧最宽 ${wing}`,
    detent: { min: "最小", compact: "适中", default: "默认", wide: "宽", tall: "高", max: "最大", plus60: "+60", plus120: "+120" },
    preset: { compact: "紧凑", default: "默认", large: "宽大" },
  },
  screenshot: "截图",
  editor: "岛屿编辑",
  todoList: "任务清单",
  music: "音乐",
  clipboardHistory: "剪贴板历史",
  shelf: "文件中转",
  screenshots: "截图历史",
  timer: "计时器",
  calendar: "日历",
  shelfCount: (count) => `文件中转里有 ${count} 个文件`,
  sideMore: (count) => `还有 ${count} 项，展开查看`,
  overflowMore: (count) => `还有 ${count} 项放不下，点开查看`,
  overflowPanel: "放不下的项目",
  headerMore: (count) => `更多页面（还有 ${count} 个）`,
  headerMoreMenu: "更多页面",
  hoverPreview: "悬停预览",
  hoverPreviewCard: {
    todaySummary: "今日一切就绪 · 点击展开",
    agentWaiting: (count) => (count > 1 ? `等待处理 · 共 ${count} 个会话` : "等待处理"),
    agentRunning: (count) => (count > 1 ? `运行中 · 共 ${count} 个会话` : "运行中"),
    agentActive: (count) => `${count} 个活跃会话`,
    todoInProgress: (remaining) => (remaining > 1 ? `进行中 · 剩余 ${remaining} 项` : "正在进行"),
    todoRemaining: (count) => `今日剩余 ${count} 项待办`,
    unreadCount: (count) => `${count} 条未读消息`,
    timerRunning: "计时进行中",
    timerPaused: "计时已暂停",
    play: "播放",
    pause: "暂停",
    nextTrack: "下一曲",
    open: "打开",
    prevCard: "上一张预览",
    nextCard: "下一张预览",
  },
  deviceInUse: {
    camera: (apps) => (apps ? `${apps} 正在使用摄像头，点击打开隐私设置` : "摄像头正在使用，点击打开隐私设置"),
    microphone: (apps) => (apps ? `${apps} 正在使用麦克风，点击打开隐私设置` : "麦克风正在使用，点击打开隐私设置"),
  },
  deviceAppSeparator: "、",
  levelPopup: { volume: (percent) => `音量 ${percent}%`, brightness: (percent) => `亮度 ${percent}%`, muted: "已静音", mutedShort: "静音" },
  deviceAlert: {
    connected: (name) => `${name} 已连接`,
    disconnected: (name) => `${name} 已断开`,
    batteryLow: (name) => `${name} 电量低`,
    charging: "正在充电",
    unplugged: "已拔下电源",
    battery: (percent) => `电量 ${percent}%`,
  },
  capsLock: {
    name: "大写锁定",
    on: "大写锁定已开启",
    off: "大写锁定已关闭",
    short: "大写",
    shortOff: "小写",
    password: "大写开着 · 正在输密码",
    passwordShort: "密码",
    numOn: "数字锁定已开启",
    numOff: "数字锁定已关闭",
    numShort: "数字",
    numShortOff: "数字关",
    badge: "大写锁定开着",
    badgeClick: "大写锁定开着，点一下关掉",
  },
  shellOpen: {
    menuLabel: "用浮屿处理…",
    pickTitle: (count) => (count === 1 ? "用哪个插件处理这个项目？" : `用哪个插件处理这 ${count} 个项目？`),
    pickBody: (name, count) => (count === 1 ? name : `${name} 等 ${count} 个项目`),
    saveToShelf: "存入文件中转",
    noHandlerTitle: "没有插件能处理这些文件",
    noHandlerBody: (count) => (count === 1 ? "已启用的插件里没有声明处理这种文件。" : `这 ${count} 个文件的类型，已启用的插件都没有声明处理。`),
    unreadableTitle: "无法读取选中的项目",
    unreadableBody: "项目已被移走，或是程序和脚本这类浮屿不会交给插件的类型。",
    failedTitle: (handler) => `${handler} 没有处理成功`,
    failedBody: (reason) => reason,
    dropTextTitle: "拖入了一段文本",
    dropUrlTitle: "拖入了一个链接",
    dropImageTitle: "拖入了一张图片",
    dropOpenTextActions: "文本动作 / 翻译",
    dropOpenAsk: "快问 AI",
  },
  layoutEditor: "布局编辑",
  firstHint: {
    tips: {
      agent: "Agent 会话显示在这里，点岛看全部",
      message: "新消息来了，点一下岛就能看",
      tuck: "岛藏在顶边，鼠标碰一下就回来",
      collapsedMenu: "右键收起的岛，能挑显示什么、调大小",
      pageSwipe: "展开后在面板上左右滑动就能翻页",
      expandShortcut: "设个快捷键，随时展开岛",
      quietMode: "嫌岛挡东西？游戏、全屏时能自动贴边",
    },
    connectTools: "连接更多工具",
    openSettings: "去设置",
    turnOff: "不再显示小贴士",
    gotIt: "知道了",
  },
  pluginLoading: "加载中…",
  pluginWindowWaiting: "正在等插件恢复…",
  pluginWaiting: {
    title: (id) => `插件 ${id} 仍在等待依赖`,
    body: (services) => `等待服务：${services}`,
  },
  v2Migration: {
    notice: (count) => `检测到 ${count} 个旧版插件，官方插件已换成新版 @fuyu/*`,
    viewGuide: "查看迁移说明",
    gotIt: "知道了",
  },
  pointerMonitor: {
    active: (names) => `插件正在监听鼠标：${names}`,
    stopAria: "停止并撤销该插件鼠标监听权限",
    openSettingsAria: "打开插件权限设置",
  },
  layerNotice: (shortcut) => (shortcut ? `岛退到窗口下面，再按 ${shortcut} 回来` : "岛退到窗口下面，点托盘图标可以叫回来"),
  spaceNotice: (desktop) => `桌面 ${desktop}`,
  pageArrow: { previous: (page) => `上一页：${page}`, next: (page) => `下一页：${page}` },
  emptyGreeting: {
    senderName: "浮屿",
    helloTitle: "你好，这是浮屿",
    helloBody: "空岛已就绪，点一下打开引导或插件市场",
    readyTitle: "浮屿已就绪",
    readyBody: "随时可以点开岛屿或在设置里装插件",
    openGuide: "打开新手引导",
    gotIt: "知道了",
  },
  sideDock: {
    title: "侧边翼",
    openAria: "展开侧边翼",
    pinAria: "钉住常驻",
    closeAria: "收起侧边翼",
    openSettingsAria: "配置侧边翼布局",
    emptyHint: "这一侧还没有分配页面，可在设置 → 岛 → 侧边翼里拖入任意页面。",
    pageNames: {
      agents: "AI Agent",
      qq: "消息",
      translation: "翻译",
    },
  },
};

export const en: IslandText = {
  appName: "Fuyu",
  homePage: "Home",
  focusing: (taskTitle) => `Focusing: ${taskTitle}`,
  pendingTodos: (count) => (count === 1 ? "1 todo left" : `${count} todos left`),
  agentSession: (provider, title) => `${provider} is working on: ${title}`,
  agentNeedsYou: (provider) => `${provider} needs you`,
  agentFailed: (provider) => `${provider} hit an error`,
  lyricLine: (text) => `Now singing: ${text}`,
  nowPlaying: (text) => `Now playing: ${text}`,
  openMusic: "Open music controls",
  collapse: "Collapse",
  collapseIsland: "Collapse island",
  minimizeToTray: "Minimize to tray",
  minimizeToMenuBar: "Minimize to the menu bar",
  taskbarHandle: "Drag to move along the taskbar",
  tuckToTop: "Tuck to top edge",
  resetPosition: "Reset",
  resetPositionLabel: "Reset island to the top center of the primary screen",
  arrangeItems: "Arrange…",
  changeTheme: "Change theme…",
  openSettings: "Settings…",
  resize: {
    menu: "Resize…",
    reset: "Reset size",
    done: "Done",
    keys: "Arrow keys nudge",
    collapsedWidth: (extra) => `Bar width ${extra}`,
    notchWing: (wing) => `Side width ${wing}`,
    detent: { min: "Min", compact: "Medium", default: "Default", wide: "Wide", tall: "Tall", max: "Max", plus60: "+60", plus120: "+120" },
    preset: { compact: "Compact", default: "Default", large: "Large" },
  },
  screenshot: "Screenshot",
  editor: "Island editor",
  todoList: "Tasks",
  music: "Music",
  clipboardHistory: "Clipboard history",
  shelf: "File shelf",
  screenshots: "Screenshot history",
  timer: "Timer",
  calendar: "Calendar",
  shelfCount: (count) => (count === 1 ? "1 file on the shelf" : `${count} files on the shelf`),
  sideMore: (count) => `${count} more, open the island to see them`,
  overflowMore: (count) => (count === 1 ? "1 more item that did not fit" : `${count} more items that did not fit`),
  overflowPanel: "Items that did not fit",
  headerMore: (count) => (count === 1 ? "More pages (1 more)" : `More pages (${count} more)`),
  headerMoreMenu: "More pages",
  hoverPreview: "Hover preview",
  hoverPreviewCard: {
    todaySummary: "All clear today · Click to open",
    agentWaiting: (count) => (count > 1 ? `Needs attention · ${count} sessions` : "Needs attention"),
    agentRunning: (count) => (count > 1 ? `Running · ${count} sessions` : "Running"),
    agentActive: (count) => (count === 1 ? "1 active session" : `${count} active sessions`),
    todoInProgress: (remaining) => (remaining > 1 ? `In progress · ${remaining} left` : "In progress"),
    todoRemaining: (count) => (count === 1 ? "1 task left today" : `${count} tasks left today`),
    unreadCount: (count) => (count === 1 ? "1 unread message" : `${count} unread messages`),
    timerRunning: "Timer running",
    timerPaused: "Timer paused",
    play: "Play",
    pause: "Pause",
    nextTrack: "Next track",
    open: "Open",
    prevCard: "Previous preview",
    nextCard: "Next preview",
  },
  deviceInUse: {
    camera: (apps) => (apps ? `${apps} using the camera; click for privacy settings` : "Camera in use; click for privacy settings"),
    microphone: (apps) => (apps ? `${apps} using the microphone; click for privacy settings` : "Microphone in use; click for privacy settings"),
  },
  deviceAppSeparator: ", ",
  levelPopup: { volume: (percent) => `Volume ${percent}%`, brightness: (percent) => `Brightness ${percent}%`, muted: "Muted", mutedShort: "Off" },
  deviceAlert: {
    connected: (name) => `${name} connected`,
    disconnected: (name) => `${name} disconnected`,
    batteryLow: (name) => `${name} battery low`,
    charging: "Charging",
    unplugged: "On battery",
    battery: (percent) => `Battery ${percent}%`,
  },
  capsLock: {
    name: "Caps Lock",
    on: "Caps Lock On",
    off: "Caps Lock Off",
    short: "CAPS",
    shortOff: "caps",
    password: "Caps Lock on · password",
    passwordShort: "PW",
    numOn: "Num Lock On",
    numOff: "Num Lock Off",
    numShort: "NUM",
    numShortOff: "num",
    badge: "Caps Lock is on",
    badgeClick: "Caps Lock is on, click to turn it off",
  },
  shellOpen: {
    menuLabel: "Handle with Fuyu…",
    pickTitle: (count) => (count === 1 ? "Which plugin should handle this item?" : `Which plugin should handle these ${count} items?`),
    pickBody: (name, count) => (count === 1 ? name : `${name} and ${count - 1} more`),
    saveToShelf: "Save to File Shelf",
    noHandlerTitle: "No plugin can handle these files",
    noHandlerBody: (count) => (count === 1 ? "None of the enabled plugins handles this kind of file." : `None of the enabled plugins handles these ${count} kinds of file.`),
    unreadableTitle: "Could not read the selected items",
    unreadableBody: "The items were moved, or are programs and scripts, which Fuyu never hands to plugins.",
    failedTitle: (handler) => `${handler} did not finish`,
    failedBody: (reason) => reason,
    dropTextTitle: "Text dropped on the island",
    dropUrlTitle: "Link dropped on the island",
    dropImageTitle: "Image dropped on the island",
    dropOpenTextActions: "Text actions / Translate",
    dropOpenAsk: "Quick Ask",
  },
  layoutEditor: "Layout editor",
  firstHint: {
    tips: {
      agent: "Agent sessions here — click for all",
      message: "New message — click island to read",
      tuck: "Tucked at top — hover edge to recall",
      collapsedMenu: "Right-click to pick items or resize",
      pageSwipe: "Swipe sideways to turn open pages",
      expandShortcut: "Set a shortcut to open anytime",
      quietMode: "Auto-tuck in games & full screen",
    },
    connectTools: "Connect more tools",
    openSettings: "Open settings",
    turnOff: "Stop showing tips",
    gotIt: "Got it",
  },
  pluginLoading: "Loading…",
  pluginWindowWaiting: "Waiting for the plugin…",
  pluginWaiting: {
    title: (id) => `Plugin ${id} is still waiting for what it needs`,
    body: (services) => `Waiting for: ${services}`,
  },
  v2Migration: {
    notice: (count) => `${count} old ${count === 1 ? "plugin" : "plugins"} found; official plugins moved to @fuyu/*`,
    viewGuide: "View upgrade guide",
    gotIt: "Got it",
  },
  pointerMonitor: {
    active: (names) => `Pointer monitored by: ${names}`,
    stopAria: "Stop and revoke pointer monitor access",
    openSettingsAria: "Open plugin permission settings",
  },
  layerNotice: (shortcut) => (shortcut ? `Going behind windows; press ${shortcut} to bring it back` : "Going behind windows; the tray icon brings it back"),
  spaceNotice: (desktop) => `Desktop ${desktop}`,
  pageArrow: { previous: (page) => `Previous: ${page}`, next: (page) => `Next: ${page}` },
  emptyGreeting: {
    senderName: "Fuyu",
    helloTitle: "Hi, this is Fuyu",
    helloBody: "Empty island ready — open the guide or market",
    readyTitle: "Fuyu is ready",
    readyBody: "Open the island or install plugins in Settings anytime",
    openGuide: "Open welcome guide",
    gotIt: "Got it",
  },
  sideDock: {
    title: "Side dock",
    openAria: "Open side dock",
    pinAria: "Pin open",
    closeAria: "Collapse side dock",
    openSettingsAria: "Configure side docks",
    emptyHint: "No pages assigned to this side yet. Drag any page here in Settings → Island → Side docks.",
    pageNames: {
      agents: "AI Agent",
      qq: "Messages",
      translation: "Translate",
    },
  },
};
