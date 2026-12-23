type Layout = "island" | "classic" | "fuyu:columns" | "fuyu:seven";
type Tab = "island" | "features" | "agents" | "notify" | "general" | "plugins" | "about";
type Region = "bar" | "panel" | "display" | "look" | "place" | "motion" | "wings";

export type SettingsIslandFirstText = {
  layout: {
    menu: string;
    row: string;
    menuHint: string;
    names: Record<Layout, string>;
    ideas: Record<Layout, string>;
    defaultMark: string;
    pluginMark: string;
    crashedTitle: (plugin: string) => string;
    crashedHint: string;
    disablePlugin: string;
    openMonitor: string;
    dismiss: string;
    escapedNotice: string;
  };
  tabs: Record<Tab, string>;
  pagesOf: (tab: string) => string;
  mapTitle: string;
  mapHint: string;
  regions: Record<Region, string>;
  regionHints: Record<Region, string>;
  featuresTitle: string;
  featuresHint: string;
  featureGroups: { core: string; other: string };
  featureFilters: { all: string; on: string; off: string };
  featureEnabled: string;
  featureDisabled: string;
  toggleFeature: (name: string) => string;
  enabled: (on: number, total: number) => string;
  allFeatures: string;
  open: string;
  alertsHint: string;
  openAlerts: string;
  on: string;
  off: string;
};

export const zhCN: SettingsIslandFirstText = {
  layout: {
    menu: "窗口排法",
    row: "设置窗口的排法",
    menuHint: "换一种设置窗口的排法，里面的设置不变",
    names: { island: "以岛为中心", classic: "经典侧栏", "fuyu:columns": "三栏递进", "fuyu:seven": "七入口" },
    ideas: {
      island: "顶部分大类，点岛上的哪一块就改哪一块",
      classic: "左侧栏列出全部设置页，和以前一样",
      "fuyu:columns": "区域、页、设置从左到右三栏，没有标签页",
      "fuyu:seven": "七个平级入口，页内一排分段，功能和插件在一个工作台里",
    },
    defaultMark: "默认",
    pluginMark: "插件",
    crashedTitle: (plugin) => `布局插件「${plugin}」运行出错，已临时切回经典侧栏`,
    crashedHint: "你的设置数据没有受影响，可以在内存监控中查看错误或停用该插件。",
    disablePlugin: "停用此插件",
    openMonitor: "打开内存监控",
    dismiss: "知道了",
    escapedNotice: "已通过快捷键切回经典侧栏布局。",
  },
  tabs: { island: "岛", features: "功能", agents: "AI Agent", notify: "通知", general: "通用", plugins: "插件", about: "关于" },
  pagesOf: (tab) => `${tab}的设置页`,
  mapTitle: "岛",
  mapHint: "点岛上的哪一块，右边就改哪一块",
  regions: { bar: "收起的岛", panel: "展开的面板", display: "文字与刘海", look: "外观", place: "位置与大小", motion: "展开与贴边", wings: "侧边翼" },
  regionHints: {
    bar: "收起时放什么：中心图案、状态灯和各个小块",
    panel: "展开后有哪些页面、顺序和尺寸",
    display: "收起的岛上的文字、+N 和刘海屏的显示",
    look: "主题、配色、材质和圆角",
    place: "放在哪块屏幕、离顶部多远、多大",
    motion: "怎么展开、怎么收起、什么时候贴边隐藏",
    wings: "屏幕左右两侧的侧边翼",
  },
  featuresTitle: "全部功能",
  featuresHint: "点左侧或下方任意功能直接配置，开关可随时就地切换。",
  featureGroups: { core: "核心功能", other: "其他模块" },
  featureFilters: { all: "全部", on: "已开启", off: "未开启" },
  featureEnabled: "已开启",
  featureDisabled: "已关闭",
  toggleFeature: (name) => `切换${name}`,
  enabled: (on, total) => `已开 ${on} / ${total}`,
  allFeatures: "全部功能",
  open: "设置",
  alertsHint: "这个功能的提醒放在「通知」里。",
  openAlerts: "去设置提醒",
  on: "开",
  off: "关",
};

export const en: SettingsIslandFirstText = {
  layout: {
    menu: "Window layout",
    row: "Settings window layout",
    menuHint: "Arrange the Settings window differently; the settings stay the same",
    names: { island: "Island first", classic: "Classic sidebar", "fuyu:columns": "Three columns", "fuyu:seven": "Seven entries" },
    ideas: {
      island: "Categories on top; click a part of the island to change it",
      classic: "Every settings page in a sidebar, as before",
      "fuyu:columns": "Areas, pages and settings in three columns, with no tabs",
      "fuyu:seven": "Seven flat entries with one row of sections; features and plugins share a workbench",
    },
    defaultMark: "Default",
    pluginMark: "Plugin",
    crashedTitle: (plugin) => `Layout plugin "${plugin}" crashed; switched back to Classic sidebar`,
    crashedHint: "Your settings are unaffected. You can disable this plugin or inspect the error in Memory monitor.",
    disablePlugin: "Disable plugin",
    openMonitor: "Open Memory monitor",
    dismiss: "Dismiss",
    escapedNotice: "Switched back to Classic sidebar via escape shortcut.",
  },
  tabs: { island: "Island", features: "Features", agents: "AI Agent", notify: "Alerts", general: "General", plugins: "Plugins", about: "About" },
  pagesOf: (tab) => `${tab} pages`,
  mapTitle: "Island",
  mapHint: "Click a part of the island to change it on the right",
  regions: { bar: "Collapsed bar", panel: "Expanded panel", display: "Text & notch", look: "Look", place: "Position & size", motion: "Expand & tuck", wings: "Side wings" },
  regionHints: {
    bar: "What the collapsed bar shows: the center, status lights and items",
    panel: "Which pages it opens with, their order and size",
    display: "Collapsed text, +N and how it sits around a notch",
    look: "Theme, colors, material and corners",
    place: "Which screen, how far from the top, how big",
    motion: "How it expands, collapses and tucks away when idle",
    wings: "The wings on the left and right screen edges",
  },
  featuresTitle: "All features",
  featuresHint: "Pick any feature on the left or below to configure it, and toggle switches anytime.",
  featureGroups: { core: "Core features", other: "Other modules" },
  featureFilters: { all: "All", on: "Enabled", off: "Off" },
  featureEnabled: "Enabled",
  featureDisabled: "Disabled",
  toggleFeature: (name) => `Toggle ${name}`,
  enabled: (on, total) => `${on} / ${total} on`,
  allFeatures: "All features",
  open: "Settings",
  alertsHint: "This feature's alerts live under Alerts.",
  openAlerts: "Set up alerts",
  on: "On",
  off: "Off",
};
