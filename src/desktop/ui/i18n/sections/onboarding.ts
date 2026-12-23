import { en as pushEn, zhCN as pushZhCN, type OnboardingPushText } from "./onboarding-push.ts";
import type { DirectorSceneGroup, DirectorSceneId } from "../../windows/onboarding/directorScenes.ts";
import type { OnboardingModule } from "../../windows/onboarding/personas.ts";

export type OnboardingFormId = "top" | "pill" | "notch" | "bottom" | "left" | "right" | "taskbar";

export type OnboardingText = {
  windowTitle: string;
  stepOf: (step: number, total: number) => string;
  stepCounter: (step: number, total: number) => string;
  stepJump: (label: string) => string;
  exit: string;
  skipStep: string;
  back: string;
  backToSummary: string;
  next: string;
  startTour: string;
  doneSetup: string;
  close: string;
  escHint: string;
  islandName: string;
  noIsland: string;
  noIslandMac: string;
  trackLabels: Record<"firstRun" | "whatsNew" | "setup", string>;
  stages: Record<"hello" | "shape" | "outfit" | "permissions" | "play" | "release", string>;
  whatsNewStages: Record<"whatsNewNotes" | "whatsNewForms", string>;
  setupStages: Record<"agentCards" | "agentConnect" | "push", string>;
  director: {
    playing: (scene: string) => string;
    paused: string;
    userControl: string;
    pause: string;
    resume: string;
    playAll: string;
    restoreAnchor: string;
    nextScene: string;
    stripTitle: string;
    stripHint: string;
    groups: Record<DirectorSceneGroup, string>;
    scenes: Record<DirectorSceneId, string>;
    notifyTitle: string;
    notifyBody: string;
  };
  community: {
    title: string;
    collapsed: string;
    sub: string;
    hide: string;
    modalTitle: string;
    modalHint: string;
    validUntil: (date: string) => string;
    savedAt: (time: string) => string;
    close: string;
    qrAlt: string;
  };
  hello: {
    title: string;
    lead: string;
    emblemTitle: string;
    emblemHint: string;
    language: string;
    previewLabel: string;
    previewItems: [string, string, string];
  };
  shape: {
    title: string;
    lead: string;
    formTitle: string;
    tourForms: string;
    stopTourForms: string;
    forms: Record<OnboardingFormId, string>;
    formHints: Record<OnboardingFormId, string>;
    taskbarLook: string;
    themesTitle: string;
    theme: string;
    look: string;
    solid: string;
    glassHint: string;
    jellyfishStyle: string;
    jellyVector: string;
    jellyPixel: string;
    motionTitle: string;
    playMotion: string;
    motions: Record<"unified" | "pop" | "lively" | "snappy" | "soft" | "none", string>;
  };
  outfit: {
    title: string;
    lead: string;
    tourStart: string;
    tourStop: string;
    demoThis: string;
    personaQuestion: string;
    personas: Record<"code" | "office" | "study" | "fun", string>;
    list: (names: string[]) => string;
    takenOff: (names: string) => string;
    selectedCount: (on: number, total: number) => string;
    stickers: string;
    stickersHint: string;
    previewLabel: string;
    enabledBadge: string;
    disabledBadge: string;
    modules: Record<OnboardingModule, string>;
    moduleDescs: Record<OnboardingModule, string>;
  };
  sideDockSplit: {
    title: string;
    desc: string;
    recommendedBadge: string;
    activeBadge: string;
    splitBtn: string;
    resetBtn: string;
    previewBtn: string;
    stopPreviewBtn: string;
    tuneBtn: string;
    zonesLabel: string;
    zoneLeft: string;
    zoneLeftItems: string;
    zoneTop: string;
    zoneTopItems: string;
    zoneRight: string;
    zoneRightItems: string;
  };
  play: {
    title: string;
    lead: (song: boolean, agent: boolean) => string;
    stars: (done: number, total: number) => string;
    allDone: string;
    hover: string;
    click: string;
    expandBy: string;
    expandHover: string;
    expandClick: string;
    drop: string;
    dropMac: string;
    dropHint: string;
    shortcut: (keys: string) => string;
    shortcutHint: string;
    winV: string;
  };
  permissions: {
    title: string;
    lead: string;
    allGranted: string;
    later: string;
  };
  whatsNew: {
    title: (version: string) => string;
    upgradedFrom: (from: string, to: string) => string;
    releasedAt: (date: string) => string;
    stats: (sections: number, items: number) => string;
    spanStats: (versions: number, items: number) => string;
    lead: string;
    spanLead: string;
    allVersions: string;
    tabsLabel: string;
    allHighlights: string;
    autoGroups: {
      general: string;
      agent: string;
      panel: string;
      appearance: string;
      wing: string;
      fix: string;
    };
    tryLive: string;
    nextFormsHint: string;
    nextSettingsHint: (count: number) => string;
    loading: string;
    empty: string;
    openHistory: string;
    formsTitle: string;
    formsLead: string;
    settingsTitle: string;
    settingsLead: (from: string | null) => string;
    settingsListLabel: string;
    openSettings: string;
    tryChanged: string;
    finish: string;
  };
  push: OnboardingPushText;
  agentCards: {
    title: string;
    lead: string;
    recommended: (label: string) => string;
    recommendedBadge: string;
  };
  agentConnect: {
    title: string;
    lead: string;
    remote: string;
    agents: string;
    marker: string;
  };
  bundle: {
    contains: string;
  };
  origin: {
    title: string;
    hint: string;
    sync: { label: string; desc: string; action: string };
    profile: { label: string; desc: string; action: string; pickTitle: string; note: string };
    bundles: {
      label: string;
      desc: string;
      pickHint: string;
      install: (count: number) => string;
      queueInstall: (count: number) => string;
      pickFirst: string;
      note: string;
      openMarket: string;
      loadingCatalog: string;
      refreshCatalog: string;
      emptyCatalog: string;
      personaMatchHint: (count: number) => string;
      personaQueueAction: (count: number) => string;
      noPersonaMatch: string;
      freshNotice: string;
    };
    offline: {
      label: string;
      desc: string;
      title: string;
      hint: string;
      importNodeTitle: string;
      importNodeDesc: string;
      importNodeAction: string;
      importingNode: string;
      importNodeDone: string;
      importNodeGuideToggle: string;
      importNodeFile: string;
      importNodeUrls: string;
      importNodeSha256: string;
      copy: string;
      copied: string;
      importFuyuTitle: string;
      importFuyuDesc: string;
      importFuyuNeedsNode: string;
      manualToggleLabel: string;
      manualToggleHint: string;
      importFuyuPick: string;
      importFuyuInspecting: string;
      importFuyuConfirm: (count: number) => string;
      importFuyuInstalling: string;
      importFuyuWillInstallTitle: (count: number) => string;
      importFuyuSignerChanged: string;
      importFuyuSkippedTitle: (count: number) => string;
      importFuyuDone: (installed: number, failed: number) => string;
      importFuyuDoneWithFailed: (installed: number, failed: number, names: string) => string;
      importFuyuBlocked: string;
      importFuyuOfficialNoIndex: string;
      importFuyuOfficialRevocationsMissing: string;
      importFuyuOfficialRevocationsStale: string;
      importFuyuRevoked: string;
      importFuyuRevokedWithReason: (reason: string) => string;
      importFuyuOfficialNoIndexHint: string;
      importFuyuRefreshMarket: string;
      importFuyuMissingDeps: (deps: string) => string;
      importFuyuExcludedDeps: (deps: string) => string;
      importFuyuDuplicate: string;
      importFuyuCircular: string;
      emptyIslandAction: string;
      emptyIslandDesc: string;
    };
    skip: { label: string; desc: string };
  };
  runtime: {
    checking: string;
    downloading: string;
    mirror: (source: string) => string;
    size: (doneMb: string, totalMb: string) => string;
    sizeUnknown: (doneMb: string) => string;
    failed: string;
    retry: string;
    openOffline: string;
    queuedSummary: (count: number) => string;
    installingSummary: (done: number, total: number) => string;
    failedSummary: (failed: number) => string;
    doneSummary: (count: number) => string;
    itemWaitingNode: string;
    itemQueued: string;
    itemInstalling: string;
    itemPhaseDownload: string;
    itemPhaseInstall: string;
    itemPhaseStart: string;
    itemInstalled: string;
    itemFailed: string;
    itemRetry: string;
    queuedBanner: string;
    hostDisabledBanner: string;
    allDoneBanner: (count: number) => string;
    closeConfirmTitle: string;
    closeConfirmBody: (count: number) => string;
    closeConfirmStay: string;
    closeConfirmCancel: string;
  };
  release: {
    title: string;
    lead: string;
    summaryForm: string;
    summaryMotion: string;
    summaryModules: (count: number) => string;
    launchAtStartup: string;
    launchAtStartupMac: string;
    launchAtStartupHint: string;
    launchAtStartupHintMac: string;
    extensionsTitle: string;
    extensionsHint: string;
    agentSetupTitle: string;
    agentSetupDesc: string;
    agentSetupDone: string;
    agentSetupAction: string;
    agentSetupActionAgain: string;
    mailTitle: string;
    mailDesc: string;
    mailAction: string;
    openSettings: string;
    findLater: string;
    findByGear: string;
    findByGearMac: string;
    findBySearch: string;
    findByMenu: string;
    finish: string;
  };
  greeting: Record<"hello" | "ready", { title: string; body: string }>;
  demo: {
    song: string;
    artist: string;
    source: string;
    agentTitle: string;
    agentPrompt: string;
  };
};

export const zhCN: OnboardingText = {
  windowTitle: "欢迎使用浮屿",
  stepOf: (step, total) => `第 ${step} 步，共 ${total} 步`,
  stepCounter: (step, total) => `${step} / ${total}`,
  stepJump: (label) => `回到「${label}」`,
  exit: "稍后再说",
  skipStep: "跳过此步",
  back: "上一步",
  backToSummary: "返回收尾",
  next: "下一步",
  startTour: "开始定制浮屿",
  doneSetup: "完成配置",
  close: "关闭引导",
  escHint: "按 Esc 随时退出",
  islandName: "浮屿",
  noIsland: "岛现在藏起来了。点托盘图标让它出来，引导会跟着它。",
  noIslandMac: "岛现在藏起来了。点菜单栏里的浮屿图标让它出来，引导会跟着它。",
  trackLabels: {
    firstRun: "首次安装引导",
    whatsNew: "版本更新引导",
    setup: "进阶配置工作区",
  },
  stages: {
    hello: "认识浮屿",
    shape: "形态与外观",
    outfit: "能力全景",
    permissions: "系统权限",
    play: "上手体验",
    release: "准备就绪",
  },
  whatsNewStages: {
    whatsNewNotes: "版本说明",
    whatsNewForms: "新设置与试玩",
  },
  setupStages: {
    agentCards: "会话样式",
    agentConnect: "连接代理",
    push: "手机推送",
  },
  director: {
    playing: (scene) => `自动演示：${scene}`,
    paused: "自动演示已暂停",
    userControl: "已交由你操控真岛",
    pause: "暂停",
    resume: "继续演示",
    playAll: "自动连播",
    restoreAnchor: "还原原形态",
    nextScene: "下一段",
    stripTitle: "真岛实时演播台",
    stripHint: "点击任意胶囊或分组立即在真岛上演一遍；随时可碰真岛接管，切步或关闭会自动还原原位置。",
    groups: {
      forms: "形态与吸附",
      agents: "Agent 通知",
      panels: "面板与侧翼",
    },
    scenes: {
      greet: "落岛问候",
      formPill: "悬空胶囊",
      formNotch: "刘海双翼",
      dockRight: "右侧吸附",
      dockLeft: "左侧吸附",
      dockBottom: "底边吸附",
      dockTaskbar: "任务栏嵌入",
      tuck: "贴边收起",
      collapse: "唤出回位",
      agentApproval: "审批弹窗",
      agentQuestion: "提问卡片",
      agentYourTurn: "等待回复",
      agentDone: "任务完成",
      agentFailed: "运行异常",
      agentStack: "多条堆叠",
      dashboard: "Fuyu 看板",
      agents: "Agent 页",
      music: "音乐歌词",
      sideSplit: "一键分流",
      sideRight: "右侧翼抽屉",
      sideLeft: "左侧翼抽屉",
    },
    notifyTitle: "你好啊，我在这儿 👋",
    notifyBody: "我是浮屿，平时安静停在屏幕边缘，有事才展开。",
  },
  community: {
    title: "浮屿微信交流群",
    collapsed: "微信交流群",
    sub: "点击卡片居中放大扫码，欢迎交流与反馈",
    hide: "收起",
    modalTitle: "浮屿微信用户交流群",
    modalHint: "打开微信扫一扫加入交流群 · 点击空白处或按 Esc 关闭",
    validUntil: (date) => `当前群码有效至 ${date}`,
    savedAt: (time) => `现在连不上，群码上次更新于 ${time}`,
    close: "关闭二维码",
    qrAlt: "浮屿微信交流群二维码",
  },
  hello: {
    title: "你好，这就是浮屿",
    lead: "亮着的就是真正的岛：平时安静地停在屏幕边缘，有事才优雅变大。一分钟带你挑形态、定外观、搭功能并亲手试一下。",
    emblemTitle: "浮屿 · 你的桌面悬浮效率岛",
    emblemHint: "点一下水母切换矢量 / 像素画风",
    language: "界面语言",
    previewLabel: "接下来会一起完成",
    previewItems: ["挑形态与外观", "搭核心能力", "真岛试一下"],
  },
  shape: {
    title: "选一种形态，捏成喜欢的样子",
    lead: "每一次选择都会立刻作用于真正的岛；切换形态或开合动画时，真岛会现场演示给你看。",
    formTitle: "形态与停靠位置",
    tourForms: "轮播形态",
    stopTourForms: "停止轮播",
    forms: {
      top: "贴顶",
      pill: "悬空药丸",
      notch: "刘海",
      bottom: "底边",
      left: "左侧",
      right: "右侧",
      taskbar: "任务栏",
    },
    formHints: {
      top: "紧贴屏幕顶边，自然向下展开",
      pill: "离顶悬空 10px，四角全圆角带投影",
      notch: "贴合屏幕刘海，左右双翼显示状态",
      bottom: "贴在屏幕底边，向上展开",
      left: "竖向细条停靠屏幕左侧",
      right: "竖向细条停靠屏幕右侧",
      taskbar: "直接嵌入任务栏空白槽位",
    },
    taskbarLook: "任务栏外观",
    themesTitle: "主题与质感",
    theme: "深色还是浅色",
    look: "质感",
    solid: "纯色",
    glassHint: "透出桌面壁纸的毛玻璃。颜色、流动和模糊在「设置 → 岛 → 材质与圆角」里调。系统关掉「透明效果」或读不到壁纸（目前 Mac 上）时显示为纯色玻璃。",
    jellyfishStyle: "水母画风",
    jellyVector: "矢量",
    jellyPixel: "像素",
    motionTitle: "开合动画",
    playMotion: "真岛试播",
    motions: {
      unified: "一体弹",
      pop: "Q 弹",
      lively: "灵动",
      snappy: "利落",
      soft: "柔和",
      none: "无动画",
    },
  },
  outfit: {
    title: "核心能力全景，按需装配",
    lead: "先选一个日常场景快速搭配，再自由增减下面各项内置能力；点击「在真岛演示」或开启自动巡礼，顶部真岛会切到对应页面展示。",
    tourStart: "自动巡礼已选",
    tourStop: "停止巡礼",
    demoThis: "在真岛打开这一页",
    personaQuestion: "你平时主要用电脑做什么？（可多选，再点一次撤回）",
    personas: {
      code: "写代码",
      office: "办公",
      study: "学习",
      fun: "娱乐",
    },
    list: (names) => names.join("、"),
    takenOff: (names) => `已卸下：${names}。点能力卡就能装回，以后在设置里也行。`,
    selectedCount: (on, total) => `已开启 ${on} / ${total}`,
    stickers: "功能贴纸",
    stickersHint: "点击卡片开关对应内置能力",
    previewLabel: "当前聚焦能力",
    enabledBadge: "已开启",
    disabledBadge: "未开启",
    modules: {
      todo: "待办",
      calendar: "日历",
      music: "音乐",
      agents: "AI Agent",
      translation: "翻译",
      shelf: "文件中转",
      mail: "邮箱",
      screenshot: "截图",
      clipboard: "剪贴板",
      timer: "计时器",
      voice: "语音输入",
    },
    moduleDescs: {
      todo: "随手记任务、项目分组与每日笔记",
      calendar: "日程提醒，开会前在岛上倒计时",
      music: "悬浮播放控制、律动波形与同步歌词",
      agents: "Claude / Codex 等代理状态灯、审批与用量环",
      translation: "快捷键弹窗即时翻译，不打断阅读",
      shelf: "拖到岛上暂存文件，切窗口随时拖出",
      mail: "新邮件提醒与岛内快速预览回复",
      screenshot: "选区标注、置顶贴图与录屏",
      clipboard: "全局热键秒开剪贴板历史与图片预览",
      timer: "在收起的岛上安静倒计时、番茄钟与休息提醒",
      voice: "本地离线语音转文字，直接存待办或复制",
    },
  },
  sideDockSplit: {
    title: "左右侧翼一键分流，给主岛减负",
    desc: "开的功能多时，顶岛只留核心状态，把待办、剪贴板、文件中转、日历分流到左右侧翼抽屉，信息不再拥挤。",
    recommendedBadge: "新功能",
    activeBadge: "已开启分流",
    splitBtn: "一键分流并预览",
    resetBtn: "还原全回顶岛",
    previewBtn: "预览侧翼",
    stopPreviewBtn: "收起预览",
    tuneBtn: "微调侧翼",
    zonesLabel: "三区自动分流方案",
    zoneLeft: "左侧翼",
    zoneLeftItems: "日历 · 消息",
    zoneTop: "顶部主岛（精简）",
    zoneTopItems: "看板 · Agent · 音乐 · 计时",
    zoneRight: "右侧翼",
    zoneRightItems: "待办 · 剪贴板 · 中转 · 截图 · 翻译",
  },
  play: {
    title: "在真岛上试一下",
    lead: (song, agent) =>
      song && agent ? "岛上正放着演示歌曲和演示 Agent。亲手完成下面的小任务，每完成一个亮一颗星。"
        : song ? "岛上正放着演示歌曲。亲手完成下面的小任务，每完成一个亮一颗星。"
          : agent ? "岛上有一个演示 Agent 在干活。亲手完成下面的小任务，每完成一个亮一颗星。"
            : "亲手完成下面的小任务，每完成一个亮一颗星。",
    stars: (done, total) => `${done} / ${total}`,
    allDone: "全部完成，你已经上手了。",
    hover: "把鼠标停在岛上，让它展开",
    click: "点一下岛，让它展开",
    expandBy: "展开方式",
    expandHover: "悬停",
    expandClick: "点击",
    drop: "从桌面或资源管理器拖一个文件到岛上",
    dropMac: "从桌面或访达拖一个文件到岛上",
    dropHint: "文件只记路径，不会被移动。",
    shortcut: (keys) => `按一下 ${keys}，剪贴板会弹出来`,
    shortcutHint: "在任何程序里都能这样打开。",
    winV: "也用 Win+V 打开",
  },
  permissions: {
    title: "先开几个 macOS 权限",
    lead: "你选的功能要用到下面这些系统权限，开了以后下一步练习和日常快捷键才能直接生效。",
    allGranted: "权限都已允许，你选的功能都可以直接用。",
    later: "现在不开也可以点「跳过此步」，以后在「设置 → 通用 → 系统权限」里随时能补开。",
  },
  whatsNew: {
    title: (version) => (version ? `浮屿 v${version.replace(/^v/i, "")} 更新亮点` : "这个版本的新变化"),
    upgradedFrom: (from, to) => `已从 v${from.replace(/^v/i, "")} 升级至 v${to.replace(/^v/i, "")}`,
    releasedAt: (date) => `发布于 ${date}`,
    stats: (sections, items) => `${sections} 大主题 · ${items} 项升级`,
    spanStats: (versions, items) => `${versions} 个版本 · ${items} 项升级`,
    lead: "按主题整理了本次版本的核心变化，点标签可快速筛选，带按钮的主题支持直接在顶部真岛试看。",
    spanLead: "上次看过之后发了好几个版本，按版本从新到旧排好了，点标签可以只看某一版。",
    allVersions: "全部版本",
    tabsLabel: "更新亮点分类",
    allHighlights: "全部亮点",
    autoGroups: {
      general: "更多升级",
      agent: "AI Agent",
      panel: "岛与面板",
      appearance: "形态与外观",
      wing: "左右侧翼",
      fix: "问题修复",
    },
    tryLive: "真岛试看",
    nextFormsHint: "下一步可直接在真岛试玩新形态与左右侧翼",
    nextSettingsHint: (count) => `下一步看看新加的 ${count} 项设置`,
    loading: "正在读取版本说明…",
    empty: "当前版本已更新就绪，可以在设置 → 关于 → 更新日志中查看完整记录。",
    openHistory: "查看完整版本历史",
    formsTitle: "在真岛上试试新形态与左右侧翼",
    formsLead: "点下面任意形态或一键分流，真岛与左右侧翼会立刻实时响应，随时可以还原。",
    settingsTitle: "设置里新加了这些",
    settingsLead: (from) => `${from ? `从 v${from.replace(/^v/i, "")} 升级以来，` : "这一版"}设置里多了下面这些，按设置页分好了。去设置里看，带 NEW 标记的就是它们。`,
    settingsListLabel: "新加的设置",
    openSettings: "去设置里看看",
    tryChanged: "这几版也改了岛的形态或左右侧翼，下面可以直接在真岛上试。",
    finish: "我知道了，继续使用",
  },
  push: pushZhCN,
  agentCards: {
    title: "选一种 Agent 会话布局",
    lead: "挑一个看着顺眼的布局，标了推荐的是默认搭配，以后在「设置 → AI Agent → 会话列表」里随时可换。",
    recommended: (label) => `${label}（推荐）`,
    recommendedBadge: "推荐",
  },
  agentConnect: {
    title: "连上你的 AI 代理",
    lead: "按顺序三步：有 SSH 远程电脑就先加上；连接你在用的 AI 代理；再打开回复状态标记。以后在「设置 → AI Agent」里都能改。",
    remote: "1. SSH 远程电脑（可跳过）",
    agents: "2. 选 AI 代理并连接",
    marker: "3. 回复状态标记（推荐打开）",
  },
  bundle: {
    contains: "包含插件",
  },
  origin: {
    title: "你从哪来？",
    hint: "选一项帮你更快配好，以后也能在设置里弄。",
    sync: { label: "从旧电脑同步", desc: "用 WebDAV 或局域网，把旧电脑上的设置和数据接过来", action: "打开同步设置" },
    profile: {
      label: "导入配置包",
      desc: "用旧电脑导出的 .fuyu-profile，一次装好插件、配好设置",
      action: "选择配置包…",
      pickTitle: "选择浮屿配置包",
      note: "会结束引导并打开设置，先列出要装和要改的，确认后才动。",
    },
    bundles: {
      label: "按身份装插件",
      desc: "选几个合你用法的套装，直接在引导里装好",
      pickHint: "可以多选，选好后直接在引导内安装",
      install: (count) => `立即安装 ${count} 个套装`,
      queueInstall: (count) => `排队安装 ${count} 个套装`,
      pickFirst: "先选一个套装",
      note: "无需离开引导页；运行环境未就绪时会先排队，就绪后自动开始安装，装完即在岛上亮起。",
      openMarket: "去插件市场查看更多",
      loadingCatalog: "正在读取市场套装目录…",
      refreshCatalog: "重新获取目录",
      emptyCatalog: "当前还没拉到市场目录，可以重试或直接走下面的离线入口。",
      personaMatchHint: (count) => `已按当前身份匹配 ${count} 个推荐市场套装`,
      personaQueueAction: (count) => `引导内安装这 ${count} 个套装`,
      noPersonaMatch: "当前身份暂无匹配的推荐套装，可去插件市场挑选。",
      freshNotice: "所选套装包含刚上架的插件，请留意来源与权限提示。",
    },
    offline: {
      label: "离线导入 / 空岛开始",
      desc: "断网或镜像不可用时，离线导入运行环境、.fuyu 包或先用空岛",
      title: "离线或无网络出口",
      hint: "以下三种方式都可以直接继续使用浮屿，不会卡在加载界面。",
      importNodeTitle: "1. 离线导入 Node 运行环境",
      importNodeDesc: "选择已下载的 Node.js 官方压缩包，校验通过后自动启动插件宿主并续装排队中的套装。",
      importNodeAction: "选择 Node 离线包…",
      importingNode: "正在校验并导入…",
      importNodeDone: "运行环境已导入，正在启动插件宿主…",
      importNodeGuideToggle: "查看离线包文件名与校验值",
      importNodeFile: "文件名",
      importNodeUrls: "镜像地址",
      importNodeSha256: "SHA-256",
      copy: "复制",
      copied: "已复制",
      importFuyuTitle: "2. 离线导入 .fuyu 插件包",
      importFuyuDesc: "可一次选择多个本地 .fuyu 包，先检查签名与依赖再确认安装。",
      importFuyuNeedsNode: "请先完成上方 Node 运行环境准备，宿主就绪后即可导入 .fuyu 插件包。",
      manualToggleLabel: "允许手动安装本地 .fuyu 插件包",
      manualToggleHint: "本地插件包未经市场审核，开启后才能安装你主动选择的 .fuyu 文件；之后可随时在设置 → 插件中关闭。",
      importFuyuPick: "选择 .fuyu 插件包…",
      importFuyuInspecting: "正在检查插件包…",
      importFuyuConfirm: (count) => `确认安装 ${count} 个插件包`,
      importFuyuInstalling: "正在安装插件包…",
      importFuyuWillInstallTitle: (count) => `将安装 ${count} 个插件包`,
      importFuyuSignerChanged: "签名与已装版本不同，原有的信任、授权和密钥会清除",
      importFuyuSkippedTitle: (count) => `以下 ${count} 个插件包不会安装`,
      importFuyuDone: (installed, failed) => (failed > 0 ? `已装好 ${installed} 个，${failed} 个未能安装` : `已装好 ${installed} 个插件包`),
      importFuyuDoneWithFailed: (installed, failed, names) => (
        installed > 0 ? `已装好 ${installed} 个，${failed} 个未能安装：${names}` : `未能安装这 ${failed} 个插件包：${names}`
      ),
      importFuyuBlocked: "官方包签名未通过，已阻止安装",
      importFuyuOfficialNoIndex: "这台电脑还没联网验证过官方插件签名，联网一次后即可安装；也可以先以空岛开始",
      importFuyuOfficialRevocationsMissing: "缺少已验证的撤销名单缓存，无法离线确认该官方插件未被撤销，联网刷新一次市场目录后即可安装；也可以先以空岛开始",
      importFuyuOfficialRevocationsStale: "本机缓存的撤销名单已过期或落后于市场目录，无法离线确认该官方插件未被撤销，联网刷新一次市场目录后即可安装；也可以先以空岛开始",
      importFuyuRevoked: "该版本已被市场撤销，无法安装",
      importFuyuRevokedWithReason: (reason) => `该版本已被市场撤销，无法安装：${reason}`,
      importFuyuOfficialNoIndexHint: "联网获取一次市场目录即可校验官方包签名，或直接先以空岛开始。",
      importFuyuRefreshMarket: "联网验证市场目录",
      importFuyuMissingDeps: (deps) => `缺少依赖：${deps}`,
      importFuyuExcludedDeps: (deps) => `所依赖的包未能安装：${deps}`,
      importFuyuDuplicate: "同批次中重复，已跳过",
      importFuyuCircular: "存在循环依赖，无法安装",
      emptyIslandAction: "先以空岛开始",
      emptyIslandDesc: "暂不安装任何插件，直接进入轻盈空岛，以后随时可以在设置里装。",
    },
    skip: { label: "先以空岛开始", desc: "暂不装套装，直接进入空岛，以后随时在设置里装" },
  },
  runtime: {
    checking: "正在后台检查运行环境（Node.js）…",
    downloading: "正在后台准备运行环境（Node.js）",
    mirror: (source) => `当前镜像源：${source}`,
    size: (doneMb, totalMb) => `${doneMb} / ${totalMb} MB`,
    sizeUnknown: (doneMb) => `已下载 ${doneMb} MB`,
    failed: "运行环境准备失败，可重试或改用离线导入",
    retry: "一键重试",
    openOffline: "使用离线入口",
    queuedSummary: (count) => `已排队 ${count} 个插件，等运行环境就绪后自动开装`,
    installingSummary: (done, total) => `正在引导内安装插件：${done} / ${total}`,
    failedSummary: (failed) => `有 ${failed} 个插件安装失败，可单独重试`,
    doneSummary: (count) => `已装好 ${count} 个插件，岛上对应功能已就绪`,
    itemWaitingNode: "等待运行环境",
    itemQueued: "排队中",
    itemInstalling: "安装中",
    itemPhaseDownload: "下载中",
    itemPhaseInstall: "写入中",
    itemPhaseStart: "启动中",
    itemInstalled: "已安装",
    itemFailed: "失败",
    itemRetry: "重试",
    queuedBanner: "运行环境仍在后台准备，就绪后会自动依次安装下面这些插件。",
    hostDisabledBanner: "插件宿主未开启，请先启用宿主或改用下方离线 / 空岛出口。",
    allDoneBanner: (count) => `已安装 ${count} 个插件，岛上对应页面与项目已亮起。`,
    closeConfirmTitle: "还有插件尚未安装完成",
    closeConfirmBody: (count) => (count > 0 ? `还有 ${count} 个插件没装完，关闭会取消它们。` : "还有排队中的套装没装完，关闭会取消它们。"),
    closeConfirmStay: "继续等待",
    closeConfirmCancel: "确认取消并关闭",
  },
  release: {
    title: "浮屿已就绪",
    lead: "点「开始使用」后演示内容会收起，真正的岛会安静留在屏幕边缘。",
    summaryForm: "形态",
    summaryMotion: "动效",
    summaryModules: (count) => `已启 ${count} 项能力`,
    launchAtStartup: "开机时启动",
    launchAtStartupMac: "登录 Mac 时启动",
    launchAtStartupHint: "登录 Windows 后岛自动出现",
    launchAtStartupHintMac: "登录 Mac 后岛自动出现",
    extensionsTitle: "按需进阶配置",
    extensionsHint: "以下为可选项，随时可以在设置里再弄。",
    agentSetupTitle: "配置 AI Agent 与手机推送",
    agentSetupDesc: "选会话布局、连接 Agent、可选接入飞书 / Telegram 推送",
    agentSetupDone: "已配置",
    agentSetupAction: "去配置",
    agentSetupActionAgain: "再次查看",
    mailTitle: "添加邮箱账号",
    mailDesc: "在岛上接收新邮件提醒与快速预览",
    mailAction: "去设置",
    openSettings: "打开全部设置",
    findLater: "以后想改什么",
    findByGear: "展开岛，点齿轮进设置；右键托盘里的浮屿图标也能进。",
    findByGearMac: "展开岛，点齿轮进设置；点菜单栏里的浮屿图标也能进。",
    findBySearch: "设置里有搜索框，想改什么直接搜。",
    findByMenu: "右键收起的岛，选显示哪些内容、调整大小。",
    finish: "开始使用",
  },
  greeting: {
    hello: { title: "你好啊，我在这儿 👋", body: "我是浮屿，就住在屏幕顶部。跟着引导认识一下我吧。" },
    ready: { title: "浮屿已就绪", body: "有事我会在这里叫你。鼠标停在岛上就能打开我。" },
  },
  demo: {
    song: "海边的风",
    artist: "浮屿演示",
    source: "浮屿",
    agentTitle: "新手引导演示",
    agentPrompt: "给待办加上按项目分组",
  },
};

export const en: OnboardingText = {
  windowTitle: "Welcome to Fuyu",
  stepOf: (step, total) => `Step ${step} of ${total}`,
  stepCounter: (step, total) => `${step} / ${total}`,
  stepJump: (label) => `Go back to ${label}`,
  exit: "Not now",
  skipStep: "Skip step",
  back: "Back",
  backToSummary: "Back to finish",
  next: "Next",
  startTour: "Customize Fuyu",
  doneSetup: "Done",
  close: "Close the guide",
  escHint: "Press Esc to leave at any time",
  islandName: "Fuyu",
  noIsland: "The island is hidden. Click the tray icon to bring it back, and the guide will follow it.",
  noIslandMac: "The island is hidden. Click the Fuyu icon in the menu bar to bring it back, and the guide will follow it.",
  trackLabels: {
    firstRun: "First-run Tour",
    whatsNew: "What's New",
    setup: "Setup Workspace",
  },
  stages: {
    hello: "Welcome",
    shape: "Form & Look",
    outfit: "Capabilities",
    permissions: "Permissions",
    play: "Try it",
    release: "Ready",
  },
  whatsNewStages: {
    whatsNewNotes: "Release Notes",
    whatsNewForms: "New Settings",
  },
  setupStages: {
    agentCards: "Layout",
    agentConnect: "Connect",
    push: "Phone push",
  },
  director: {
    playing: (scene) => `Auto-demo: ${scene}`,
    paused: "Auto-demo paused",
    userControl: "You're in control",
    pause: "Pause",
    resume: "Resume",
    playAll: "Play reel",
    restoreAnchor: "Restore form",
    nextScene: "Next scene",
    stripTitle: "Live island showcase",
    stripHint: "Click any scene or group to watch it live on the real island; your original position restores automatically.",
    groups: {
      forms: "Forms & dock",
      agents: "Agent alerts",
      panels: "Panels & wings",
    },
    scenes: {
      greet: "Greeting",
      formPill: "Floating pill",
      formNotch: "Notch wings",
      dockRight: "Dock right",
      dockLeft: "Dock left",
      dockBottom: "Dock bottom",
      dockTaskbar: "Taskbar",
      tuck: "Edge tuck",
      collapse: "Reveal back",
      agentApproval: "Approval",
      agentQuestion: "Question",
      agentYourTurn: "Your turn",
      agentDone: "Done",
      agentFailed: "Failed",
      agentStack: "Stacked",
      dashboard: "Fuyu panel",
      agents: "Agents tab",
      music: "Music tab",
      sideSplit: "One-click split",
      sideRight: "Right wing",
      sideLeft: "Left wing",
    },
    notifyTitle: "Hi there, I'm up here 👋",
    notifyBody: "I'm Fuyu — quiet at the screen edge until something needs you.",
  },
  community: {
    title: "WeChat Community",
    collapsed: "WeChat Group",
    sub: "Click card to enlarge & scan with WeChat",
    hide: "Hide",
    modalTitle: "Fuyu WeChat Community",
    modalHint: "Scan with WeChat to join · Click backdrop or press Esc to close",
    validUntil: (date) => `QR valid through ${date}`,
    savedAt: (time) => `Can't connect right now. QR last updated ${time}`,
    close: "Close QR code",
    qrAlt: "Fuyu WeChat community QR code",
  },
  hello: {
    title: "Hi, this is Fuyu",
    lead: "That's the real island lit up above: quiet while you focus, expanding when something needs you. Take a minute to pick its form, look, and tools.",
    emblemTitle: "Fuyu · Your Floating Desktop Island",
    emblemHint: "Click the jellyfish to switch Vector / Pixel",
    language: "Language",
    previewLabel: "What we'll do next",
    previewItems: ["Form & look", "Pick tools", "Try it live"],
  },
  shape: {
    title: "Pick a form and shape it your way",
    lead: "Every change applies live to the real island. Try switching forms or motion presets to watch it react.",
    formTitle: "Form & Docking",
    tourForms: "Tour forms",
    stopTourForms: "Stop tour",
    forms: {
      top: "Top",
      pill: "Pill",
      notch: "Notch",
      bottom: "Bottom",
      left: "Left",
      right: "Right",
      taskbar: "Taskbar",
    },
    formHints: {
      top: "Flush against the top screen edge",
      pill: "Floats 10px below the top with soft shadow",
      notch: "Wraps the display notch with left & right wings",
      bottom: "Docks along the bottom edge and opens upward",
      left: "Slim vertical bar docked on the left edge",
      right: "Slim vertical bar docked on the right edge",
      taskbar: "Embeds directly inside the Windows taskbar",
    },
    taskbarLook: "Taskbar look",
    themesTitle: "Themes & Surface",
    theme: "Dark or light",
    look: "Surface",
    solid: "Solid",
    glassHint: "Frosted glass showing your desktop wallpaper. Colors, flow and blur are in Settings → Island → Material and corners. With Transparency effects off, or no wallpaper to read (on Mac for now), the glass stays solid.",
    jellyfishStyle: "Jellyfish",
    jellyVector: "Vector",
    jellyPixel: "Pixel",
    motionTitle: "Open/close motion",
    playMotion: "Play live",
    motions: {
      unified: "Unified",
      pop: "Pop",
      lively: "Lively",
      snappy: "Snappy",
      soft: "Soft",
      none: "None",
    },
  },
  outfit: {
    title: "Choose the capabilities you'll use",
    lead: "Start with a preset that matches your workflow, then toggle built-in capabilities and preview any tab live on the real island.",
    tourStart: "Auto-tour enabled",
    tourStop: "Stop tour",
    demoThis: "Open on real island",
    personaQuestion: "What do you mostly use your computer for? (Pick any; click again to undo)",
    personas: {
      code: "Coding",
      office: "Work",
      study: "Study",
      fun: "Leisure",
    },
    list: (names) => names.join(", "),
    takenOff: (names) => `Taken off: ${names}. Click a card to put one back, or do it in Settings later.`,
    selectedCount: (on, total) => `${on} / ${total} on`,
    stickers: "Feature stickers",
    stickersHint: "Click any card to turn that capability on or off",
    previewLabel: "Focused capability",
    enabledBadge: "Enabled",
    disabledBadge: "Off",
    modules: {
      todo: "Todos",
      calendar: "Calendar",
      music: "Music",
      agents: "AI agents",
      translation: "Translate",
      shelf: "File shelf",
      mail: "Mail",
      screenshot: "Screenshots",
      clipboard: "Clipboard",
      timer: "Timer",
      voice: "Voice input",
    },
    moduleDescs: {
      todo: "Quick tasks, project groups & daily notes",
      calendar: "Schedules & collapsed pre-meeting countdown",
      music: "Floating controls, live wave & synced lyrics",
      agents: "Status lights, inline approvals & usage rings",
      translation: "Instant hotkey translation popup",
      shelf: "Drop files to hold & drag out anywhere",
      mail: "Incoming mail alerts & quick replies",
      screenshot: "Snip, pin on top & screen recording",
      clipboard: "Global hotkey history & image previews",
      timer: "Collapsed countdown, Pomodoro & break alerts",
      voice: "Offline local speech-to-text into todos",
    },
  },
  sideDockSplit: {
    title: "One-click split to left & right wings",
    desc: "Keep the top island light with core status while offloading todos, clipboard, shelf and calendar to screen-edge wings.",
    recommendedBadge: "New",
    activeBadge: "Split active",
    splitBtn: "Split & preview",
    resetBtn: "Move all to top",
    previewBtn: "Preview wings",
    stopPreviewBtn: "Hide preview",
    tuneBtn: "Fine-tune",
    zonesLabel: "Three-zone offload layout",
    zoneLeft: "Left wing",
    zoneLeftItems: "Calendar · Messages",
    zoneTop: "Top island (lean)",
    zoneTopItems: "Fuyu · Agents · Music · Timer",
    zoneRight: "Right wing",
    zoneRightItems: "Todos · Clipboard · Shelf · Snip · Translate",
  },
  play: {
    title: "Try it on the real island",
    lead: (song, agent) =>
      song && agent ? "The island is playing a demo song and running a demo agent. Try the quick tasks below to light each star."
        : song ? "The island is playing a demo song. Try the quick tasks below to light each star."
          : agent ? "A demo agent is at work on the island. Try the quick tasks below to light each star."
            : "Try the quick tasks below. Each one lights a star.",
    stars: (done, total) => `${done} / ${total}`,
    allDone: "All done — you've got the hang of it.",
    hover: "Rest the pointer on the island to open it",
    click: "Click the island to open it",
    expandBy: "Opens on",
    expandHover: "Hover",
    expandClick: "Click",
    drop: "Drag a file from the desktop or Explorer onto the island",
    dropMac: "Drag a file from the desktop or Finder onto the island",
    dropHint: "Only its path is kept; the file stays where it is.",
    shortcut: (keys) => `Press ${keys} and the clipboard pops up`,
    shortcutHint: "It works in any app.",
    winV: "Win+V opens it too",
  },
  permissions: {
    title: "Allow macOS permissions first",
    lead: "The features you chose rely on these macOS permissions so shortcuts and capture work right away in the next step.",
    allGranted: "All set — every feature you picked is ready to work.",
    later: "You can also click Skip step now and enable these later in Settings → General → System permissions.",
  },
  whatsNew: {
    title: (version) => (version ? `What's new in Fuyu v${version.replace(/^v/i, "")}` : "What's new in this update"),
    upgradedFrom: (from, to) => `Updated from v${from.replace(/^v/i, "")} to v${to.replace(/^v/i, "")}`,
    releasedAt: (date) => `Released ${date}`,
    stats: (sections, items) => `${sections} areas · ${items} upgrades`,
    spanStats: (versions, items) => `${versions} versions · ${items} upgrades`,
    lead: "Highlights grouped by feature area. Filter by topic or click Try live to see matching features on the real island.",
    spanLead: "Several versions came out since you last looked. They are listed newest first; pick a tab to see just one.",
    allVersions: "All versions",
    tabsLabel: "Release highlight categories",
    allHighlights: "All highlights",
    autoGroups: {
      general: "More updates",
      agent: "AI Agent",
      panel: "Island & panels",
      appearance: "Forms & look",
      wing: "Side wings",
      fix: "Fixes",
    },
    tryLive: "Try live",
    nextFormsHint: "Next: try island forms & side-dock wings live",
    nextSettingsHint: (count) => `Next: ${count} new ${count === 1 ? "setting" : "settings"}`,
    loading: "Loading release notes…",
    empty: "You're up to date. Full notes are always available in Settings → About → Changelog.",
    openHistory: "View full version history",
    formsTitle: "Try island forms & side-dock wings live",
    formsLead: "Click any form or one-click split below to see the real island and wings respond immediately.",
    settingsTitle: "New in Settings",
    settingsLead: (from) => `${from ? `Since v${from.replace(/^v/i, "")}, ` : "In this version, "}these settings were added, grouped by page. In Settings they carry a NEW badge.`,
    settingsListLabel: "New settings",
    openSettings: "Open Settings",
    tryChanged: "These versions also changed island forms or side-dock wings. Try them on the real island below.",
    finish: "Got it, continue",
  },
  push: pushEn,
  agentCards: {
    title: "Pick an agent session layout",
    lead: "Choose how sessions appear on the Agent tab. Recommended options are selected by default and stay editable in Settings → AI Agent.",
    recommended: (label) => `${label} (recommended)`,
    recommendedBadge: "Recommended",
  },
  agentConnect: {
    title: "Connect your AI agents",
    lead: "Three quick parts: add SSH remote computers if needed, connect the AI agents you use, then turn on the reply status marker.",
    remote: "1. SSH remote computers (optional)",
    agents: "2. Pick your agents and connect them",
    marker: "3. Reply status marker (recommended)",
  },
  bundle: {
    contains: "Includes",
  },
  origin: {
    title: "Where are you coming from?",
    hint: "Pick one to get set up faster. You can also do this later in Settings.",
    sync: { label: "Sync from my old computer", desc: "Bring over settings and data from your old computer with WebDAV or your local network", action: "Open sync settings" },
    profile: {
      label: "Import a profile",
      desc: "Use a .fuyu-profile from your old computer to install plugins and set things up in one go",
      action: "Choose a profile…",
      pickTitle: "Choose a Fuyu profile",
      note: "Ends the guide and opens Settings; it lists what will be installed and changed, and nothing changes until you confirm.",
    },
    bundles: {
      label: "Plugins for how I work",
      desc: "Pick bundles that match your workflow and install them right here",
      pickHint: "Pick any — installs directly inside the guide",
      install: (count) => (count === 1 ? "Install 1 bundle now" : `Install ${count} bundles now`),
      queueInstall: (count) => (count === 1 ? "Queue 1 bundle" : `Queue ${count} bundles`),
      pickFirst: "Pick a bundle first",
      note: "Stays inside onboarding. If the runtime is still preparing, selected bundles queue automatically and start once ready.",
      openMarket: "Browse full plugin market",
      loadingCatalog: "Loading market bundles…",
      refreshCatalog: "Retry catalog",
      emptyCatalog: "Market bundles are unavailable right now. Retry or use the offline options below.",
      personaMatchHint: (count) => `${count} matching market ${count === 1 ? "bundle" : "bundles"} for your role`,
      personaQueueAction: (count) => `Install ${count} ${count === 1 ? "bundle" : "bundles"} here`,
      noPersonaMatch: "No matching starter bundle for this role yet — browse the plugin market to pick your own.",
      freshNotice: "This selection includes newly published plugins; review their sources and permissions.",
    },
    offline: {
      label: "Offline import / Empty island",
      desc: "Offline or mirror failed? Import Node, .fuyu packages, or start with an empty island",
      title: "Offline & fallback options",
      hint: "Choose any of the three exits below so onboarding never gets stuck.",
      importNodeTitle: "1. Offline import Node runtime",
      importNodeDesc: "Pick an official Node.js archive to verify and install locally; queued bundles start right after.",
      importNodeAction: "Choose Node archive…",
      importingNode: "Verifying & importing…",
      importNodeDone: "Runtime imported. Starting the plugin host…",
      importNodeGuideToggle: "Show archive filename & SHA-256",
      importNodeFile: "Filename",
      importNodeUrls: "Mirror URLs",
      importNodeSha256: "SHA-256",
      copy: "Copy",
      copied: "Copied",
      importFuyuTitle: "2. Offline import .fuyu packages",
      importFuyuDesc: "Select one or more local .fuyu packages to inspect signatures and dependencies before installing.",
      importFuyuNeedsNode: "Import or finish preparing the Node runtime above before installing .fuyu packages.",
      manualToggleLabel: "Allow manual installation of local .fuyu packages",
      manualToggleHint: "Local packages are unreviewed by the market. Enable this switch explicitly before importing .fuyu files; you can turn it off anytime in Settings → Plugins.",
      importFuyuPick: "Choose .fuyu packages…",
      importFuyuInspecting: "Inspecting packages…",
      importFuyuConfirm: (count) => `Install ${count} ${count === 1 ? "package" : "packages"}`,
      importFuyuInstalling: "Installing packages…",
      importFuyuWillInstallTitle: (count) => (count === 1 ? "Will install 1 package" : `Will install ${count} packages`),
      importFuyuSignerChanged: "Signed differently from the installed version; its earlier trust, permissions and secrets will be cleared",
      importFuyuSkippedTitle: (count) => (count === 1 ? "1 package will not be installed" : `${count} packages will not be installed`),
      importFuyuDone: (installed, failed) => (failed > 0 ? `Installed ${installed}, ${failed} failed` : `Installed ${installed} ${installed === 1 ? "package" : "packages"}`),
      importFuyuDoneWithFailed: (installed, failed, names) => (
        installed > 0
          ? `Installed ${installed}; ${failed} not installed: ${names}`
          : `Could not install ${failed} ${failed === 1 ? "package" : "packages"}: ${names}`
      ),
      importFuyuBlocked: "Official signature check failed; blocked",
      importFuyuOfficialNoIndex: "This computer hasn't verified official plugin signatures online yet. Connect once to install, or start with an empty island for now.",
      importFuyuOfficialRevocationsMissing: "No verified revocation list is cached on this computer, so Fuyu cannot confirm this official plugin is not revoked. Refresh the market catalog once online to install, or start with an empty island for now.",
      importFuyuOfficialRevocationsStale: "The cached revocation list is expired or behind the market catalog, so Fuyu cannot confirm this official plugin is not revoked. Refresh the market catalog once online to install, or start with an empty island for now.",
      importFuyuRevoked: "This version has been revoked by the market and cannot be installed",
      importFuyuRevokedWithReason: (reason) => `This version has been revoked and cannot be installed: ${reason}`,
      importFuyuOfficialNoIndexHint: "Refresh the market catalog once online to verify official packages, or start with an empty island now.",
      importFuyuRefreshMarket: "Verify online now",
      importFuyuMissingDeps: (deps) => `Missing dependencies: ${deps}`,
      importFuyuExcludedDeps: (deps) => `Required dependency was skipped: ${deps}`,
      importFuyuDuplicate: "Duplicate package in this batch; skipped",
      importFuyuCircular: "Circular dependency; cannot install",
      emptyIslandAction: "Start with empty island",
      emptyIslandDesc: "Skip plugin installation for now and enter a clean empty island immediately.",
    },
    skip: { label: "Start with empty island", desc: "Enter the empty island now and install plugins later in Settings" },
  },
  runtime: {
    checking: "Checking runtime environment (Node.js) in background…",
    downloading: "Preparing runtime environment (Node.js)",
    mirror: (source) => `Mirror: ${source}`,
    size: (doneMb, totalMb) => `${doneMb} / ${totalMb} MB`,
    sizeUnknown: (doneMb) => `${doneMb} MB downloaded`,
    failed: "Runtime download failed. Retry or import offline.",
    retry: "Retry",
    openOffline: "Offline options",
    queuedSummary: (count) => `${count} ${count === 1 ? "plugin" : "plugins"} queued — will install once runtime is ready`,
    installingSummary: (done, total) => `Installing plugins in guide: ${done} / ${total}`,
    failedSummary: (failed) => `${failed} ${failed === 1 ? "plugin" : "plugins"} failed — retry individually`,
    doneSummary: (count) => `Installed ${count} ${count === 1 ? "plugin" : "plugins"} — live on the island`,
    itemWaitingNode: "Waiting for runtime",
    itemQueued: "Queued",
    itemInstalling: "Installing",
    itemPhaseDownload: "Downloading",
    itemPhaseInstall: "Installing",
    itemPhaseStart: "Starting",
    itemInstalled: "Installed",
    itemFailed: "Failed",
    itemRetry: "Retry",
    queuedBanner: "Runtime is still preparing in the background; these plugins will install automatically once ready.",
    hostDisabledBanner: "The plugin host is off. Enable it or use the offline / empty-island exits below.",
    allDoneBanner: (count) => `Installed ${count} ${count === 1 ? "plugin" : "plugins"}; new tabs and items are now active on the island.`,
    closeConfirmTitle: "Plugins are still installing",
    closeConfirmBody: (count) =>
      count === 1
        ? "1 plugin has not finished installing yet. Closing will cancel it."
        : count > 1
          ? `${count} plugins have not finished installing yet. Closing will cancel them.`
          : "Queued bundles have not finished installing yet. Closing will cancel them.",
    closeConfirmStay: "Keep installing",
    closeConfirmCancel: "Cancel and close",
  },
  release: {
    title: "You're all set",
    lead: "Click Get started to clear the demo content and keep Fuyu ready at the edge of your screen.",
    summaryForm: "Form",
    summaryMotion: "Motion",
    summaryModules: (count) => `${count} tools active`,
    launchAtStartup: "Start with Windows",
    launchAtStartupMac: "Open at Mac login",
    launchAtStartupHint: "The island appears after you sign in",
    launchAtStartupHintMac: "The island appears after you log in to your Mac",
    extensionsTitle: "Optional setup",
    extensionsHint: "You can configure these now or come back to Settings anytime.",
    agentSetupTitle: "Set up AI agents & phone push",
    agentSetupDesc: "Choose session layout, connect your agents, and optionally connect Feishu / Telegram push",
    agentSetupDone: "Configured",
    agentSetupAction: "Set up",
    agentSetupActionAgain: "Review",
    mailTitle: "Add a mail account",
    mailDesc: "Get incoming mail alerts and previews on the island",
    mailAction: "Open settings",
    openSettings: "Open all settings",
    findLater: "To change anything later",
    findByGear: "Open the island and click the gear for Settings, or right-click the Fuyu icon in the tray.",
    findByGearMac: "Open the island and click the gear for Settings, or click the Fuyu icon in the menu bar.",
    findBySearch: "Settings has a search box. Type what you want to change.",
    findByMenu: "Right-click the collapsed island to choose what it shows and to resize it.",
    finish: "Get started",
  },
  greeting: {
    hello: { title: "Hi there, I'm up here 👋", body: "I'm Fuyu and I live at the top of your screen. Follow the guide to get to know me." },
    ready: { title: "Fuyu is ready", body: "I'll call you up here when something needs you. Rest the pointer on me to open me." },
  },
  demo: {
    song: "Sea Breeze",
    artist: "Fuyu demo",
    source: "Fuyu",
    agentTitle: "Welcome guide demo",
    agentPrompt: "Group todos by project",
  },
};
