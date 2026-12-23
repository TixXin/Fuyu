export type SettingsOverviewText = {
  demo: Record<"todos" | "calendar" | "music" | "translation" | "clipboard" | "shelf" | "screenshot" | "voiceInput" | "timer" | "agents" | "messages", string>;
  featuresOn: (on: number, all: number) => string;
  basicsTitle: string;
  recentTitle: string;
  noticeTile: string;
  theme: string;
  moreThemes: string;
  customTheme: string;
  size: string;
  sizeHint: string;
  sizes: Record<"small" | "standard" | "large" | "custom", string>;
  search: {
    placeholder: string;
    pages: string;
    more: (count: number) => string;
    featureOff: string;
    needsOn: (title: string) => string;
    needsChoice: (title: string, choice: string) => string;
    empty: string;
    askGroup: string;
  };
  tone: string;
  toneHint: string;
  launchDevOff: string;
  featuresTitle: string;
  featuresFooter: string;
  open: string;
  features: Record<"todos" | "calendar" | "music" | "translation" | "clipboard" | "shelf" | "screenshot" | "voiceInput" | "timer" | "agents" | "messages", string>;
  messagesAction: string;
  nextTitle: string;
  look: string;
  lookHint: string;
  themes: string;
  themesHint: string;
  shortcuts: string;
  shortcutsHint: string;
  guide: string;
  guideHint: string;
  moreFeatures: string;
};

export const zhCN: SettingsOverviewText = {
  demo: {
    todos: "周报交给龙虾写 · 还剩 3 件",
    calendar: "周会 · 8 分钟后，班味预警",
    music: "♪ 摸鱼专用 BGM · 单曲循环中",
    translation: "Vibe coding → 氛围编程",
    clipboard: "已复制 · 投喂给 AI 的提示词",
    shelf: "「最终版_真·最终版」等 3 个文件",
    screenshot: "截图已复制 · 有图有真相",
    voiceInput: "正在听 · 「提醒我周五交周报」",
    timer: "番茄钟 · 还剩 18:40，专注中",
    agents: "Claude Code 交卷了 · 等你点头",
    messages: "饭搭子：奶茶到了，爱你老己",
  },
  featuresOn: (on, all) => `已开 ${on} / ${all}`,
  basicsTitle: "常用",
  recentTitle: "最近改过",
  noticeTile: "消息提示方式",
  theme: "主题",
  moreThemes: "更多",
  customTheme: "自定义（正在用）",
  size: "岛的大小",
  sizeHint: "收起和展开一起变。想分开调，去「岛 › 位置与尺寸」。",
  sizes: { small: "小", standard: "标准", large: "大", custom: "自定义" },
  search: {
    placeholder: "想改什么？搜设置，拼音首字母也行",
    pages: "页面",
    more: (count) => `还有 ${count} 条`,
    featureOff: "功能没开",
    needsOn: (title) => `先打开「${title}」`,
    needsChoice: (title, choice) => `先把「${title}」选成「${choice}」`,
    empty: "没找到。换个说法，或者从这些页面找：",
    askGroup: "问问交流群",
  },
  tone: "深浅模式",
  toneHint: "跟随系统时，系统切换深浅色，岛也跟着换。",
  launchDevOff: "开发版不改这项，请在正式版里设置",
  featuresTitle: "功能",
  featuresFooter: "关掉的功能会从岛上和左边菜单里藏起来，后台也停下；已有数据都保留，随时可以再打开。",
  open: "设置",
  features: {
    todos: "岛上记今天要做的事，做完打勾",
    calendar: "看日程，会议开始前在岛上提醒",
    music: "显示正在播放的歌和歌词，切歌暂停",
    translation: "选中文字按快捷键，马上翻译",
    clipboard: "记住复制过的文字和图片，随时再贴",
    shelf: "把文件拖到岛上先放着，用时再拖走",
    screenshot: "框选截图，标注、贴到屏幕上或识别文字",
    voiceInput: "按快捷键说话，本机转成文字，存成待办或笔记",
    timer: "倒计时与番茄钟，坐久了提醒你休息",
    agents: "Claude Code、Codex 在干什么、在等你，岛上一眼看到",
    messages: "QQ、微信和邮箱的新消息在岛上提醒",
  },
  messagesAction: "选来源",
  nextTitle: "接下来",
  look: "调整岛的大小和位置",
  lookHint: "收起和展开时多大、停在哪、离顶部多远。",
  themes: "换一套主题",
  themesHint: "从主题市场挑别人做好的配色和风格。",
  shortcuts: "查看所有快捷键",
  shortcutsHint: "翻页、翻译、剪贴板、截图的按键都在这里。",
  guide: "再看一遍新手引导",
  guideHint: "在真的岛上一步步演示怎么用。",
  moreFeatures: "开启更多功能",
};

export const en: SettingsOverviewText = {
  demo: {
    todos: "Lock in: ship the report · 3 left",
    calendar: "Stand-up in 8 min · no crashing out",
    music: "♪ Focusmaxxing playlist · on repeat",
    translation: "氛围编程 → Vibe coding",
    clipboard: "Copied · the prompt that finally worked",
    shelf: "final_FINAL_v7.pptx and 2 more",
    screenshot: "Screenshot copied · receipts secured",
    voiceInput: "Listening · “remind me about the Friday report”",
    timer: "Focus timer · 18:40 left, stay locked in",
    agents: "Claude Code cooked · needs your OK",
    messages: "Sam: boba's here, come touch grass",
  },
  featuresOn: (on, all) => `${on} of ${all} on`,
  basicsTitle: "Common",
  recentTitle: "Recently changed",
  noticeTile: "Show messages as",
  theme: "Theme",
  moreThemes: "More",
  customTheme: "Custom (in use)",
  size: "Size of the island",
  sizeHint: "Changes the collapsed and the open island together. To set them apart, go to Island › Size and position.",
  sizes: { small: "Small", standard: "Standard", large: "Large", custom: "Custom" },
  search: {
    placeholder: "What would you like to change?",
    pages: "Pages",
    more: (count) => `${count} more`,
    featureOff: "Feature is off",
    needsOn: (title) => `Turn on “${title}” first`,
    needsChoice: (title, choice) => `Set “${title}” to “${choice}” first`,
    empty: "Nothing found. Try another word, or start from one of these pages:",
    askGroup: "Ask the community",
  },
  tone: "Light or dark mode",
  toneHint: "With System, the island switches when your system does.",
  launchDevOff: "Dev build: set this in the installed app",
  featuresTitle: "Features",
  featuresFooter: "A feature that is off hides from the island and the menu on the left and stops working in the background. Its data is kept, so you can turn it back on any time.",
  open: "Settings",
  features: {
    todos: "Keep today's to-dos on the island and tick them off",
    calendar: "See your events and get a nudge before meetings",
    music: "See what is playing with lyrics, skip and pause",
    translation: "Select text, press a shortcut, read the translation",
    clipboard: "Keep what you copied, text and images, to paste again",
    shelf: "Drop files on the island and drag them out later",
    screenshot: "Capture a region, mark it up, pin it or read its text",
    voiceInput: "Press a shortcut and speak; it becomes text on this computer, saved as a to-do or note",
    timer: "Countdown and focus timers, with break reminders",
    agents: "See at a glance what Claude Code and Codex are doing and when they need you",
    messages: "New QQ, WeChat and mail messages show on the island",
  },
  messagesAction: "Sources",
  nextTitle: "Next",
  look: "Size and position of the island",
  lookHint: "How big it is collapsed and expanded, where it sits and how far from the top.",
  themes: "Try another theme",
  themesHint: "Pick colours and styles others made in the theme market.",
  shortcuts: "See all shortcuts",
  shortcutsHint: "Keys for pages, translation, the clipboard and screenshots.",
  guide: "Watch the guide again",
  guideHint: "A step-by-step demo on the real island.",
  moreFeatures: "Turn on more features",
};
