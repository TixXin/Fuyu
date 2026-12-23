export type DesktopWidgetsText = {
  title: string;
  description: string;
  enableTitle: string;
  enableDescription: string;
  offTitle: string;
  offDescription: string;
  offEnableAction: string;
  unsupportedNote: string;
  monitorTitle: string;
  monitorDescription: string;
  primaryBadge: string;
  monitorAuto: string;
  opacityTitle: string;
  opacityDescription: string;
  lockTitle: string;
  lockDescription: string;
  widgetsTitle: string;
  widgetsDescription: string;
  resetLayout: string;
  resetDone: string;
  openMarketTitle: string;
  openMarketDescription: string;
  openMarketAction: string;
  statusActive: string;
  statusSuspended: string;
  statusOff: string;
  weatherPluginNote: string;
  pluginWidgetDescription: (pluginName: string) => string;
  starters: {
    todos: { label: string; description: string };
    nextMeeting: { label: string; description: string };
    monthCalendar: { label: string; description: string };
    weather: { label: string; description: string };
    timer: { label: string; description: string };
    systemStatus: { label: string; description: string };
    nowPlaying: { label: string; description: string };
    lyrics: { label: string; description: string };
  };
  canvas: {
    dragAria: (name: string) => string;
    resizeAria: (name: string) => string;
    resizeHandleAria: (name: string) => string;
    duplicateAria: (name: string) => string;
    appearanceAria: (name: string) => string;
    moveMonitorAria: (name: string) => string;
    lockAria: string;
    unlockAria: string;
    removeAria: (name: string) => string;
    openSettingsAria: string;
    removedNotice: (name: string) => string;
    openSettingsAction: string;
    undoRemoveAction: string;
    dismissNotice: string;
    unavailableWidget: (name: string) => string;
    weatherUnavailableHint: string;
  };
  appearance: {
    title: string;
    close: string;
    presetLabel: string;
    presets: Record<"ios-solid" | "ios-glass", string>;
    materialLabel: string;
    materials: Record<"solid" | "liquid-glass" | "image" | "frameless", string>;
    opacityLabel: string;
    blurLabel: string;
    pickImage: string;
    pickFolder: string;
    clearImage: string;
    imageSelected: (label: string, count: number) => string;
    imageEmpty: string;
    fitLabel: string;
    fits: Record<"cover" | "contain" | "fill", string>;
    intervalLabel: string;
    intervals: Record<string, string>;
    orderLabel: string;
    orders: Record<"sequential" | "shuffle", string>;
    scrimLabel: string;
    configHeading: string;
  };
};

export const zhCN: DesktopWidgetsText = {
  title: "桌面组件",
  description: "把小组件直接放在桌面壁纸上方、普通窗口下方，回到桌面即可一眼查看。",
  enableTitle: "在桌面上显示组件",
  enableDescription: "关闭时不创建窗口、不占内存；空白桌面点击照常穿透，不抢占输入焦点。",
  offTitle: "桌面组件已关闭",
  offDescription: "开启后可把待办、天气、日历和插件小组件添加到桌面。",
  offEnableAction: "立即开启",
  unsupportedNote: "当前系统暂不支持桌面组件桌面层。",
  monitorTitle: "显示屏幕",
  monitorDescription: "选择桌面组件所在的显示器（默认主屏）。",
  primaryBadge: "主屏",
  monitorAuto: "自动跟随主屏",
  opacityTitle: "卡片不透明度",
  opacityDescription: "调整桌面卡片底色的通透程度。",
  lockTitle: "锁定桌面位置",
  lockDescription: "锁定后隐藏拖动与移除手柄，防止误触挪动卡片。",
  widgetsTitle: "桌面展示的组件",
  widgetsDescription: "复用浮屿小组件，状态与岛实时双向同步。",
  resetLayout: "恢复默认排布",
  resetDone: "已恢复默认位置",
  openMarketTitle: "桌面组件市场",
  openMarketDescription: "浏览并安装支持桌面展示的官方与社区组件。",
  openMarketAction: "去逛逛",
  statusActive: "桌面层运行中",
  statusSuspended: "遮挡休眠中",
  statusOff: "未开启",
  weatherPluginNote: "天气组件来自官方天气插件（@fuyu/weather）；其他已安装且提供桌面尺寸的插件小组件也会自动出现在列表中。",
  pluginWidgetDescription: (pluginName) => `来自插件「${pluginName}」的小组件，可在插件详情中管理其系统权限`,
  starters: {
    todos: { label: "今天的待办", description: "查看待办并单击勾选，点添加会展开岛" },
    nextMeeting: { label: "下一个会议", description: "倒计时与下一场日程，一键跳转或入会" },
    monthCalendar: { label: "月历", description: "桌面常驻整月日历与今日日程标记" },
    weather: { label: "天气", description: "实时温度、天气状况与未来预报（需官方天气插件）" },
    timer: { label: "计时器", description: "查看运行中计时器或一键开启快捷倒计时" },
    systemStatus: { label: "系统监控", description: "实时 CPU 与内存占用，遮挡自动停采省电" },
    nowPlaying: { label: "正在播放", description: "当前歌曲、封面和播放控制" },
    lyrics: { label: "歌词", description: "跟着播放进度显示当前这句和下一句" },
  },
  canvas: {
    dragAria: (name) => `拖动「${name}」`,
    resizeAria: (name) => `切换「${name}」大小`,
    resizeHandleAria: (name) => `拉伸调整「${name}」尺寸`,
    duplicateAria: (name) => `再添加一个「${name}」`,
    appearanceAria: (name) => `调整「${name}」外观与背景`,
    moveMonitorAria: (name) => `把「${name}」移到下一块屏`,
    lockAria: "锁定位置",
    unlockAria: "解锁位置",
    removeAria: (name) => `从桌面移除「${name}」`,
    openSettingsAria: "打开桌面组件设置",
    removedNotice: (name) => `已移除「${name}」，可在设置 → 外观 → 桌面组件或插件详情中加回`,
    openSettingsAction: "去设置",
    undoRemoveAction: "撤销",
    dismissNotice: "关闭提示",
    unavailableWidget: (name) => `「${name}」暂未加载`,
    weatherUnavailableHint: "请先在插件市场安装并启用官方天气插件",
  },
  appearance: {
    title: "卡片外观与配置",
    close: "完成",
    presetLabel: "一键风格",
    presets: { "ios-solid": "iOS 实底", "ios-glass": "iOS 玻璃" },
    materialLabel: "材质",
    materials: { solid: "经典", "liquid-glass": "液态玻璃", image: "背景图", frameless: "无框透明" },
    opacityLabel: "不透明度",
    blurLabel: "背景模糊",
    pickImage: "选单图",
    pickFolder: "选文件夹轮播",
    clearImage: "清除",
    imageSelected: (label, count) => (count > 1 ? `${label}（${count} 张轮播）` : label),
    imageEmpty: "尚未选择图片或文件夹",
    fitLabel: "适配",
    fits: { cover: "填充", contain: "适配", fill: "拉伸" },
    intervalLabel: "轮播间隔",
    intervals: { "30": "30 秒", "60": "1 分钟", "300": "5 分钟", "1800": "30 分钟", "3600": "1 小时" },
    orderLabel: "轮播顺序",
    orders: { sequential: "顺序", shuffle: "随机" },
    scrimLabel: "压暗保护",
    configHeading: "组件自定义项",
  },
};

export const en: DesktopWidgetsText = {
  title: "Desktop widgets",
  description: "Pin Fuyu widgets directly above your desktop wallpaper and below normal windows.",
  enableTitle: "Show widgets on desktop",
  enableDescription: "Uses zero memory when off; blank desktop areas stay click-through and never steal keyboard focus.",
  offTitle: "Desktop widgets are off",
  offDescription: "Turn on to add todos, weather, calendar, and plugin widgets to your desktop.",
  offEnableAction: "Turn on",
  unsupportedNote: "Desktop widgets are not supported on this platform yet.",
  monitorTitle: "Target display",
  monitorDescription: "Choose which display hosts the desktop widget canvas (defaults to primary).",
  primaryBadge: "Primary",
  monitorAuto: "Follow primary display",
  opacityTitle: "Card opacity",
  opacityDescription: "Adjust the translucency of desktop widget cards.",
  lockTitle: "Lock widget positions",
  lockDescription: "Hide drag and remove handles to prevent accidental moves.",
  widgetsTitle: "Widgets on desktop",
  widgetsDescription: "Reuses island widgets with instant two-way sync.",
  resetLayout: "Reset layout",
  resetDone: "Layout reset",
  openMarketTitle: "Desktop widget market",
  openMarketDescription: "Browse official and community widgets designed for your desktop.",
  openMarketAction: "Browse",
  statusActive: "Running on desktop",
  statusSuspended: "Suspended while covered",
  statusOff: "Off",
  weatherPluginNote: "The weather widget comes from @fuyu/weather; other installed plugins providing desktop-sized widgets appear in this list automatically.",
  pluginWidgetDescription: (pluginName) => `Widget from plugin "${pluginName}"; manage its system permissions in plugin details`,
  starters: {
    todos: { label: "Today's todos", description: "Check off tasks directly; adding opens the island" },
    nextMeeting: { label: "Next meeting", description: "Countdown and upcoming schedule with quick join" },
    monthCalendar: { label: "Month calendar", description: "Full month view with today's event markers" },
    weather: { label: "Weather", description: "Live temperature and forecast via official weather plugin" },
    timer: { label: "Timer", description: "Track active timers or start a quick countdown" },
    systemStatus: { label: "System status", description: "Live CPU and memory usage; pauses when covered" },
    nowPlaying: { label: "Now playing", description: "The current song, its cover and playback controls" },
    lyrics: { label: "Lyrics", description: "The current and next lyric line as the song plays" },
  },
  canvas: {
    dragAria: (name) => `Drag ${name}`,
    resizeAria: (name) => `Resize ${name}`,
    resizeHandleAria: (name) => `Drag handle to resize ${name}`,
    duplicateAria: (name) => `Add another ${name}`,
    appearanceAria: (name) => `Customize look and background for ${name}`,
    moveMonitorAria: (name) => `Move ${name} to next display`,
    lockAria: "Lock positions",
    unlockAria: "Unlock positions",
    removeAria: (name) => `Remove ${name} from desktop`,
    openSettingsAria: "Open desktop widget settings",
    removedNotice: (name) => `Removed “${name}”. Add it back in Settings › Appearance › Desktop widgets or Plugin details.`,
    openSettingsAction: "Settings",
    undoRemoveAction: "Undo",
    dismissNotice: "Dismiss notice",
    unavailableWidget: (name) => `${name} is not loaded`,
    weatherUnavailableHint: "Install and enable the official Weather plugin in Plugin Market",
  },
  appearance: {
    title: "Card appearance",
    close: "Done",
    presetLabel: "Style presets",
    presets: { "ios-solid": "iOS solid", "ios-glass": "iOS glass" },
    materialLabel: "Material",
    materials: { solid: "Classic", "liquid-glass": "Liquid glass", image: "Image", frameless: "Frameless" },
    opacityLabel: "Opacity",
    blurLabel: "Backdrop blur",
    pickImage: "Pick image",
    pickFolder: "Pick folder",
    clearImage: "Clear",
    imageSelected: (label, count) => (count > 1 ? `${label} (${count} photos)` : label),
    imageEmpty: "No image or folder selected",
    fitLabel: "Fit",
    fits: { cover: "Cover", contain: "Contain", fill: "Fill" },
    intervalLabel: "Rotate every",
    intervals: { "30": "30s", "60": "1 min", "300": "5 min", "1800": "30 min", "3600": "1 hr" },
    orderLabel: "Order",
    orders: { sequential: "Sequential", shuffle: "Shuffle" },
    scrimLabel: "Contrast scrim",
    configHeading: "Widget options",
  },
};
