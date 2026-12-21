type ColumnsArea = "features" | "island" | "ai" | "notify" | "shortcuts" | "general" | "about";
type ColumnsSection = "builtin" | "plugins" | "look" | "behavior" | "surfaces" | "models" | "agent" | "sources" | "ways";
type ColumnsLeaf =
  | "todos" | "calendar" | "messages" | "timer" | "music" | "clipboard" | "screenshot" | "translation" | "voiceInput" | "shelf" | "actions"
  | "plugins" | "pluginSettings" | "pluginMarket"
  | "theme" | "material" | "collapsed" | "panel" | "position" | "open" | "tuck" | "motion" | "sideDocks"
  | "aiServices" | "connect" | "approvals" | "sessions" | "quota" | "remote"
  | "noticeOverview" | "noticeTodos" | "noticeCalendar" | "noticeMessages" | "noticeTimer" | "noticeAgent" | "noticeSystem" | "noticeLook" | "sounds" | "push"
  | "shortcutsGlobal" | "shortcutsIsland" | "shortcutsReference"
  | "startup" | "data" | "sync" | "network" | "api" | "changed"
  | "version" | "changelog" | "pluginSystem" | "help" | "contributors" | "memory";
type SevenEntry = "overview" | "desktop" | "modules" | "ai" | "notify" | "shortcuts" | "system" | "about";
type SevenSegment =
  | "desktopLook" | "desktopLayout" | "desktopFeel"
  | "modulesMine" | "modulesMarket" | "modulesActions"
  | "aiModels" | "aiAgents" | "aiSessions" | "aiRemote"
  | "notifyControl" | "notifyLook" | "notifyPush"
  | "systemGeneral" | "systemData" | "systemApi" | "systemDiag";
type SevenModule = "installed" | "pluginSettings";

export type SettingsLayoutNavText = {
  onThisPage: string;
  other: string;
  backToList: string;
  results: (count: number) => string;
  changedCount: (count: number) => string;
  toggle: (name: string) => string;
  columns: {
    areas: Record<ColumnsArea, string>;
    areasLabel: string;
    pagesOf: (area: string) => string;
    sections: Record<ColumnsSection, string>;
    leaves: Record<ColumnsLeaf, string>;
  };
  seven: {
    entries: Record<SevenEntry, string>;
    entriesLabel: string;
    segmentsOf: (entry: string) => string;
    segments: Record<SevenSegment, string>;
    modulesLabel: string;
    moduleGroups: { builtin: string; plugins: string };
    modules: Record<SevenModule, string>;
    enabled: (on: number, total: number) => string;
  };
};

export const zhCN: SettingsLayoutNavText = {
  onThisPage: "本页",
  other: "其他",
  backToList: "返回列表",
  results: (count) => `找到 ${count} 条`,
  changedCount: (count) => `改过 ${count} 项`,
  toggle: (name) => `开关${name}`,
  columns: {
    areas: { features: "功能", island: "岛", ai: "AI", notify: "通知", shortcuts: "快捷键", general: "通用", about: "关于" },
    areasLabel: "设置区域",
    pagesOf: (area) => `${area}里的页`,
    sections: { builtin: "内置", plugins: "插件", look: "样子", behavior: "位置与动作", surfaces: "其他形态", models: "模型", agent: "Agent", sources: "谁在提醒", ways: "怎么提醒" },
    leaves: {
      todos: "待办",
      calendar: "日历",
      messages: "消息",
      timer: "计时器",
      music: "音乐",
      clipboard: "剪贴板",
      screenshot: "截图与录屏",
      translation: "翻译",
      voiceInput: "语音输入",
      shelf: "文件中转",
      actions: "动作",
      plugins: "已装插件",
      pluginSettings: "插件设置",
      pluginMarket: "插件市场",
      theme: "主题与颜色",
      material: "材质与字体",
      collapsed: "收起的岛",
      panel: "展开的面板",
      position: "位置与尺寸",
      open: "展开与收起",
      tuck: "贴边与全屏",
      motion: "动效",
      sideDocks: "侧边翼",
      aiServices: "AI 服务",
      connect: "连接",
      approvals: "审批",
      sessions: "会话显示",
      quota: "额度与花费",
      remote: "远程",
      noticeOverview: "总览",
      noticeTodos: "待办",
      noticeCalendar: "日历",
      noticeMessages: "消息",
      noticeTimer: "计时器",
      noticeAgent: "AI Agent",
      noticeSystem: "系统提示",
      noticeLook: "通知的样子",
      sounds: "声音",
      push: "手机推送",
      shortcutsGlobal: "全局",
      shortcutsIsland: "岛上",
      shortcutsReference: "速查表",
      startup: "启动与语言",
      data: "数据与备份",
      sync: "跨设备同步",
      network: "网络",
      api: "本机接口",
      changed: "改过的设置",
      version: "版本与更新",
      changelog: "更新日志",
      pluginSystem: "插件系统",
      help: "帮助",
      contributors: "贡献者",
      memory: "内存监控",
    },
  },
  seven: {
    entries: { overview: "概览", desktop: "桌面与岛", modules: "功能与插件", ai: "AI 与 Agent", notify: "通知与专注", shortcuts: "快捷键", system: "系统与数据", about: "关于与更新" },
    entriesLabel: "设置入口",
    segmentsOf: (entry) => `${entry}的分段`,
    segments: {
      desktopLook: "形态与主题",
      desktopLayout: "布局与内容",
      desktopFeel: "位置与手感",
      modulesMine: "我的模块",
      modulesMarket: "探索市场",
      modulesActions: "动作流",
      aiModels: "模型服务",
      aiAgents: "Agent 接入",
      aiSessions: "会话与用量",
      aiRemote: "远程与手机",
      notifyControl: "总控与勿扰",
      notifyLook: "样式与音效",
      notifyPush: "手机推送",
      systemGeneral: "常规与同步",
      systemData: "数据与网络",
      systemApi: "本机接口与 MCP",
      systemDiag: "诊断与性能",
    },
    modulesLabel: "功能和插件",
    moduleGroups: { builtin: "内置功能", plugins: "插件" },
    modules: { installed: "已装插件", pluginSettings: "插件设置" },
    enabled: (on, total) => `${on}/${total}`,
  },
};

export const en: SettingsLayoutNavText = {
  onThisPage: "On this page",
  other: "Other",
  backToList: "Back to the list",
  results: (count) => `${count} found`,
  changedCount: (count) => `${count} changed`,
  toggle: (name) => `Toggle ${name}`,
  columns: {
    areas: { features: "Features", island: "Island", ai: "AI", notify: "Alerts", shortcuts: "Shortcuts", general: "General", about: "About" },
    areasLabel: "Settings areas",
    pagesOf: (area) => `Pages in ${area}`,
    sections: { builtin: "Built in", plugins: "Plugins", look: "Look", behavior: "Position and behavior", surfaces: "Other surfaces", models: "Models", agent: "Agent", sources: "Sources", ways: "Delivery" },
    leaves: {
      todos: "To-dos",
      calendar: "Calendar",
      messages: "Messages",
      timer: "Timer",
      music: "Music",
      clipboard: "Clipboard",
      screenshot: "Screenshots",
      translation: "Translation",
      voiceInput: "Voice input",
      shelf: "File shelf",
      actions: "Actions",
      plugins: "Installed plugins",
      pluginSettings: "Plugin settings",
      pluginMarket: "Plugin market",
      theme: "Theme and colors",
      material: "Material and type",
      collapsed: "Collapsed island",
      panel: "Expanded panel",
      position: "Position and size",
      open: "Open and close",
      tuck: "Tuck and full screen",
      motion: "Motion",
      sideDocks: "Side docks",
      aiServices: "AI services",
      connect: "Connections",
      approvals: "Approvals",
      sessions: "Sessions",
      quota: "Quota and cost",
      remote: "Remote",
      noticeOverview: "Overview",
      noticeTodos: "To-dos",
      noticeCalendar: "Calendar",
      noticeMessages: "Messages",
      noticeTimer: "Timer",
      noticeAgent: "AI Agent",
      noticeSystem: "System alerts",
      noticeLook: "Notification look",
      sounds: "Sounds",
      push: "Phone push",
      shortcutsGlobal: "Global",
      shortcutsIsland: "On the island",
      shortcutsReference: "Reference",
      startup: "Startup and language",
      data: "Data and backup",
      sync: "Sync",
      network: "Network",
      api: "Local API",
      changed: "Changed settings",
      version: "Version and updates",
      changelog: "Changelog",
      pluginSystem: "Plugin system",
      help: "Help",
      contributors: "Contributors",
      memory: "Memory monitor",
    },
  },
  seven: {
    entries: { overview: "Overview", desktop: "Desktop and island", modules: "Features and plugins", ai: "AI and agents", notify: "Alerts and focus", shortcuts: "Shortcuts", system: "System and data", about: "About and updates" },
    entriesLabel: "Settings entries",
    segmentsOf: (entry) => `Sections of ${entry}`,
    segments: {
      desktopLook: "Shape and theme",
      desktopLayout: "Layout and content",
      desktopFeel: "Position and feel",
      modulesMine: "My modules",
      modulesMarket: "Market",
      modulesActions: "Actions",
      aiModels: "Model services",
      aiAgents: "Agent setup",
      aiSessions: "Sessions and usage",
      aiRemote: "Remote and phone",
      notifyControl: "Control and quiet",
      notifyLook: "Look and sound",
      notifyPush: "Phone push",
      systemGeneral: "General and sync",
      systemData: "Data and network",
      systemApi: "Local API and MCP",
      systemDiag: "Diagnostics",
    },
    modulesLabel: "Features and plugins",
    moduleGroups: { builtin: "Built in", plugins: "Plugins" },
    modules: { installed: "Installed plugins", pluginSettings: "Plugin settings" },
    enabled: (on, total) => `${on}/${total}`,
  },
};
