import { en as enPage, zhCN as zhPage, type SettingsPluginPageText } from "./pluginPage.ts";
import { en as enMarket, zhCN as zhMarket, type SettingsPluginMarketText } from "./pluginMarket.ts";
import { enMobileGrant, zhMobileGrant, type PluginMobileGrantText } from "./pluginMobileGrant.ts";
import { enPointerGrant, zhPointerGrant, type PluginPointerGrantText } from "./pluginPointerGrant.ts";
import { enGrantPrompt, zhGrantPrompt, type PluginGrantPromptText } from "./pluginGrantPrompt.ts";
import { enPluginNotifications, zhPluginNotifications, type PluginNotificationsText } from "./pluginNotifications.ts";
import { enShellOpen, zhShellOpen, type PluginShellOpenText } from "./pluginShellOpen.ts";
import { enSelectionGrant, zhSelectionGrant, type PluginSelectionGrantText } from "./pluginSelectionGrant.ts";
import {
  enDesktopWidgetsGrant,
  zhDesktopWidgetsGrant,
  type PluginDesktopWidgetsGrantText,
} from "./pluginDesktopWidgetsGrant.ts";

export type PluginHostState = "running" | "waiting" | "failed" | "disabled" | "auto-disabled" | "safe-mode" | "bisect" | "loading" | "stopped" | "unloading" | "dormant";

export type HostMemoryMeasureText = "private-working-set" | "phys-footprint" | "rss";

export type BuiltinPluginName =
  | "todos"
  | "calendar"
  | "music"
  | "clipboard"
  | "screenshot"
  | "file-shelf"
  | "translation"
  | "ai-services"
  | "voice-input"
  | "timer"
  | "agents"
  | "session-ring"
  | "claude-usage"
  | "cc-connect"
  | "ssh-tunnel"
  | "local-api"
  | "center-pattern"
  | "messages"
  | "app-notices"
  | "device-events"
  | "system-levels"
  | "caps-lock"
  | "device-use"
  | "search"
  | "ask"
  | "text-actions"
  | "actions"
  | "theme-market"
  | "desktop-widgets"
  | "daily-widgets"
  | "system-widgets"
  | "peripheral-battery"
  | "sync"
  | "plugin-kernel"
  | "updater";

export type SettingsPluginHostText = {
  startingSlow: string;
  page: SettingsPluginPageText;
  marketPage: SettingsPluginMarketText;
  searchPlaceholder: string;
  noMatches: string;
  closeDetail: string;
  clearSearch: string;
  stateCol: string;
  builtinSummaries: Record<BuiltinPluginName, string>;
  builtinOffNotes: Record<"cc-connect" | "ssh-tunnel", string>;
  builtinNames: Record<BuiltinPluginName, string>;
  memoryShort: string;
  memoryTitles: Record<HostMemoryMeasureText, string>;
  memoryNotes: Record<HostMemoryMeasureText, string>;
  hostCpu: string;
  uptime: string;
  safeModes: { "third-party": string; foundation: string; minimal: string };
  devMode: string;
  states: Record<PluginHostState, string>;
  waitingFor: (services: string) => string;
  waitingReasons?: {
    noProvider: (service: string) => string;
    providerInactive: (service: string, provider: string, state: string) => string;
    providerStarting: (service: string, provider: string) => string;
  };
  serviceReplacedBy?: (service: string, by: string) => string;
  serviceYielded?: (service: string) => string;
  undeclaredBadge?: (items: string) => string;
  bisect?: {
    testing: (step: number, count: number, ids: string) => string;
    fixed: string;
    stillBroken: string;
    found: (name: string) => string;
    clear: string;
    restore: string;
  };
  autoDisabled: (errors: number, seconds: number) => string;
  heldBySafeMode: (mode: string) => string;
  cpu: string;
  calls: (count: number) => string;
  apply: string;
  timers: string;
  listeners: string;
  services: string;
  clients: string;
  resourcesCol: string;
  errors: string;
  schemaForm: {
    heading: string;
    resetBtn: string;
    resettingBtn: string;
    addItem: string;
    removeItem: (index: number) => string;
    itemLabel: (index: number) => string;
    emptyList: string;
    chooseFile: string;
    chooseFolder: string;
    noPath: string;
    secretSaved: string;
    secretUnset: string;
    secretPlaceholder: string;
    secretSave: string;
    clear: string;
    unreadable: string;
    damaged: string;
  };
  windowRules: {
    heading: string;
    openCount: (count: number) => string;
    disallowAlwaysOnTop: string;
    disallowAlwaysOnTopHint: string;
    disallowClickThrough: string;
    disallowClickThroughHint: string;
    hideAll: string;
    hideAllHint: string;
  };
  approvalGrant: {
    heading: string;
    readOnly: string;
    statusLabel: string;
    none: string;
    denyOnly: string;
    allowAndDeny: string;
    allowSessionAndDeny: string;
    grant: string;
    change: string;
    revoke: string;
    modalTitle: (name: string) => string;
    riskWarning: string;
    denyOnlyTitle: string;
    denyOnlyDesc: string;
    allowAndDenyTitle: string;
    allowAndDenyDesc: string;
    allowSessionAndDenyTitle: string;
    revokeUnsaved: string;
    allowSessionAndDenyDesc: string;
    confirm: string;
    cancel: string;
  };
  systemGrant: {
    heading: string;
    readOnly: string;
    granted: string;
    notGranted: string;
    grant: string;
    revoke: string;
    revokeAll: string;
    modalTitle: (name: string, scope: string) => string;
    riskWarning: string;
    confirm: string;
    cancel: string;
    auditHeading: string;
    outcomes: {
      succeeded: string;
      denied: string;
      rateLimited: string;
      failed: string;
      screenLocked: string;
      restrictedApp: string;
      stopped: string;
      stale: string;
    };
    scopes: {
      audio: { title: string; description: string };
      display: { title: string; description: string };
      power: { title: string; description: string };
      apps: { title: string; description: string };
      computer: { title: string; description: string };
      radio: { title: string; description: string };
      input: { title: string; description: string };
      "windows-read": { title: string; description: string };
      "windows-write": { title: string; description: string };
      "capture-screen": { title: string; description: string };
      "drag-files": { title: string; description: string };
      biometrics: { title: string; description: string };
      "agents-transcript": { title: string; description: string };
      "clipboard-read": { title: string; description: string };
    };
  };
  pointerGrant: PluginPointerGrantText;
  grantPrompt: PluginGrantPromptText;
  mcpGrant: {
    heading: string;
    hint: string;
    empty: string;
    off: string;
    toggle: (name: string) => string;
    revokeAll: string;
    auditHeading: string;
    outcomes: { succeeded: string; toolError: string; failed: string; denied: string };
  };
  selectionGrant: PluginSelectionGrantText;
  desktopWidgetsGrant: PluginDesktopWidgetsGrantText;
  shellOpen: PluginShellOpenText;
  notifications: PluginNotificationsText;
  mobileGrant: PluginMobileGrantText;
};

export const zhCN: SettingsPluginHostText = {
  startingSlow: "插件正在启动，比平时慢。电脑忙的时候可能要等几分钟，卡住了浮屿会自动重试。",
  page: zhPage,
  marketPage: zhMarket,
  searchPlaceholder: "搜索插件名称、ID 或说明…",
  noMatches: "没有匹配的插件。",
  closeDetail: "关闭",
  clearSearch: "清除搜索",
  stateCol: "状态",
  builtinSummaries: {
    todos: "待办列表、每日笔记与归档，提供 todos/v1 服务",
    calendar: "日程视图与收起的岛会前倒计时，提供 calendar/v1 服务",
    music: "媒体控制、封面取色与同步歌词，提供 media/v1 服务",
    clipboard: "剪贴板历史、独立弹窗与空格预览，提供 clipboard/v1 服务",
    screenshot: "区域截图、屏幕贴图与录屏快捷键，提供 screenshot.actions/v1 服务",
    "file-shelf": "把文件拖到岛上暂存、拖出与批量打开，提供 file-shelf/v1 服务",
    translation: "划词翻译、独立翻译窗与岛内翻译页",
    "ai-services": "模型配置、密钥管理与 AI、翻译底层服务，提供 ai/v1 和 translator/v1 服务",
    "voice-input": "按住快捷键语音转文字并写入待办或笔记",
    timer: "倒计时、番茄钟与休息提醒，提供 timers/v1 服务",
    agents: "AI 代理会话状态、工具审批与远程连接，提供 agents/v1 服务",
    "session-ring": "收起的岛上的 Agent 会话分段环；读 AI Agent 插件的会话列表",
    "claude-usage": "收起的岛上的 Agent 用量双环（Claude、Codex、GLM、Kimi）",
    "cc-connect": "设置在 通知中心 → AI Agent",
    "ssh-tunnel": "设置在 AI Agent → SSH 远程；只支持 Windows",
    "local-api": "设置在 通用 → 本机接口；转给待办、AI Agent、剪贴板的请求，那个插件关着时回 503",
    "center-pattern": "收起的岛中心的眼睛动画与随 Agent 状态变表情的宠物",
    messages: "QQ、微信提醒与多邮箱收信",
    "app-notices": "勾选的其他应用发 Windows 通知时在岛上弹横幅，默认关",
    "device-events": "耳机连接断开、蓝牙低电量与插拔电源时在岛上提示",
    "system-levels": "调节音量或亮度时在收起的岛或刘海两侧提示",
    "caps-lock": "按 Caps Lock 时在岛上提示大小写，开着时留角标",
    "device-use": "应用占用摄像头或麦克风时在收起的岛上显示图标",
    search: "一个快捷键打开岛上的搜索框，找应用、文件、插件命令、剪贴板和待办，提供 search/v1 服务",
    ask: "一个快捷键在岛上问 AI，用「AI 服务」里的模型，可以追问、存为待办或笔记；默认关，提供 ask/v1 服务",
    "text-actions": "选中文字后按快捷键，岛上弹出翻译、解释、总结、改写、存为待办、搜索等动作，插件也能加动作；默认关，提供 text-actions/v1 服务",
    actions: "运行你建的「动作」：不写代码的步骤文件，出现在剪贴板 Ctrl+K、划词动作条和快捷键里；提供 actions/v1 服务",
    "theme-market": "浏览、预览并应用社区主题或保存为本地预设",
    "desktop-widgets": "在桌面壁纸层摆放多屏小组件画布，支持外观与背景媒体",
    "daily-widgets": "今日、番茄钟、打卡、习惯、喝水、便签、倒数日、世界时钟、日出日落与年进度小组件",
    "system-widgets": "CPU 与内存、电池、网速、快捷启动小组件，以及收起条上的时钟与电量",
    "peripheral-battery": "收起条与面板上的蓝牙外设电量显示及低电量提醒",
    sync: "通过本地文件夹、WebDAV 或局域网在多台设备间同步待办、剪贴板与设置",
    "plugin-kernel": "常驻插件内核与系统原语服务（系统上下文、显示与媒体授权、窗口、捕获、OCR 与拖拽）",
    updater: "后台检查版本更新与应用内安装",
  },
  builtinOffNotes: {
    "cc-connect": "关掉后手机推送的 cc-connect 通道也停用",
    "ssh-tunnel": "关掉后反向隧道结束",
  },
  builtinNames: {
    todos: "待办",
    calendar: "日历",
    music: "音乐和歌词",
    clipboard: "剪贴板",
    screenshot: "截图和录屏",
    "file-shelf": "文件中转",
    translation: "快捷翻译",
    "ai-services": "AI 服务",
    "voice-input": "语音输入",
    timer: "计时器",
    agents: "AI 代理",
    "session-ring": "会话环",
    "claude-usage": "Claude 用量",
    "cc-connect": "cc-connect 手机连接",
    "ssh-tunnel": "SSH 代理隧道",
    "local-api": "本机接口",
    "center-pattern": "中心图案",
    messages: "消息",
    "app-notices": "其他应用的通知",
    "device-events": "设备提示",
    "system-levels": "音量和亮度提示",
    "caps-lock": "大写锁定提示",
    "device-use": "摄像头和麦克风提示",
    search: "统一搜索",
    ask: "岛上快问",
    "text-actions": "划词动作条",
    actions: "动作",
    "theme-market": "主题市场",
    "desktop-widgets": "桌面组件",
    "daily-widgets": "日常小组件",
    "system-widgets": "系统小组件",
    "peripheral-battery": "外设电量",
    sync: "数据同步",
    "plugin-kernel": "系统原语内核",
    updater: "自动更新",
  },
  memoryShort: "内存",
  memoryTitles: { "private-working-set": "内存（私有工作集）", "phys-footprint": "内存（phys_footprint）", rss: "内存（工作集）" },
  memoryNotes: {
    "private-working-set": "和任务管理器「内存」一栏的算法一样。",
    "phys-footprint": "和活动监视器「内存」一栏的算法一样。",
    rss: "插件进程自己报的常驻内存，含共享页，比实际占用大。",
  },
  hostCpu: "累计 CPU",
  uptime: "已运行",
  safeModes: { "third-party": "停用第三方插件", foundation: "只留主体和基座", minimal: "只留必需的部分" },
  devMode: "开发模式（热重载）",
  states: {
    running: "运行中",
    waiting: "等待中",
    failed: "启动失败",
    disabled: "已停用",
    "auto-disabled": "已自动停用",
    "safe-mode": "被安全模式拦下",
    bisect: "排查停用中",
    loading: "加载中",
    stopped: "已停止",
    unloading: "正在停止",
    dormant: "用到时才加载",
  },
  waitingFor: (services) => `在等服务：${services}`,
  waitingReasons: {
    noProvider: (service) => `没有插件提供 ${service}`,
    providerInactive: (service, provider, state) => `${provider} 提供 ${service}，但它${state}`,
    providerStarting: (service, provider) => `${provider} 正在启动以提供 ${service}`,
  },
  serviceReplacedBy: (service, by) => `服务 ${service} 已由插件 ${by} 接管`,
  serviceYielded: (service) => `已让出服务 ${service}`,
  undeclaredBadge: (items) => `未在清单声明：${items}`,
  bisect: {
    testing: (step, count, ids) => `第 ${step} 步：已临时停用 ${count} 个插件（${ids}），问题消失了吗？`,
    fixed: "问题消失了",
    stillBroken: "问题还在",
    found: (name) => `问题出在「${name}」，先让它保持停用`,
    clear: "停掉你装的插件后问题还在，所以不是它们引起的，已全部恢复。",
    restore: "结束并恢复全部",
  },
  autoDisabled: (errors, seconds) => `${seconds} 秒内出错 ${errors} 次，先停用到浮屿下次启动；你的开关没变。`,
  heldBySafeMode: (mode) => `安全模式（${mode}）下不启动这个插件。`,
  cpu: "CPU",
  calls: (count) => `${count} 次回调`,
  apply: "启动耗时",
  timers: "定时器",
  listeners: "监听器",
  services: "服务",
  clients: "界面文件",
  resourcesCol: "活跃资源",
  errors: "出错",
  schemaForm: {
    heading: "插件设置",
    resetBtn: "恢复默认设置",
    resettingBtn: "正在恢复…",
    addItem: "添加",
    removeItem: (index) => `删除第 ${index} 项`,
    itemLabel: (index) => `第 ${index} 项`,
    emptyList: "还没有条目",
    chooseFile: "选择文件…",
    chooseFolder: "选择文件夹…",
    noPath: "未选择",
    secretSaved: "已保存",
    secretUnset: "未设置",
    secretPlaceholder: "输入新值",
    secretSave: "保存",
    clear: "清除",
    unreadable: "现在读不出这个插件的设置文件，可能正被别的程序占用。原来的设置没有动，过一会儿再试。",
    damaged: "这个插件的设置文件坏了，也没有可用的备份。坏的文件留在它的数据目录里。恢复默认设置后，把插件关掉再打开就能用。",
  },
  windowRules: {
    heading: "独立窗口",
    openCount: (count) => `${count} 个活动窗口`,
    disallowAlwaysOnTop: "不允许置顶",
    disallowAlwaysOnTopHint: "禁止此插件的独立窗口始终置顶",
    disallowClickThrough: "不允许点击穿透",
    disallowClickThroughHint: "禁止此插件将窗口设为鼠标穿透",
    hideAll: "隐藏全部窗口",
    hideAllHint: "立即隐藏并阻止显示此插件的全部独立窗口",
  },
  approvalGrant: {
    heading: "处理 Agent 审批",
    readOnly: "它能看到 Agent 在等你审批什么，不能替你允许或拒绝。",
    statusLabel: "替你处理审批",
    none: "未允许",
    denyOnly: "只允许拒绝",
    allowAndDeny: "允许和拒绝",
    allowSessionAndDeny: "允许、本会话允许和拒绝",
    grant: "允许",
    change: "改范围",
    revoke: "收回",
    modalTitle: (name) => `允许「${name}」处理 Agent 审批`,
    riskWarning: "它替你允许，就等于你本人同意 Agent 运行命令、改文件。只在完全信任它时开启允许或本会话放行。",
    denyOnlyTitle: "只允许拒绝（推荐）",
    denyOnlyDesc: "它只能替你拒绝危险的请求，不能替你允许。",
    allowAndDenyTitle: "允许和拒绝",
    allowAndDenyDesc: "它能替你单次允许或拒绝 Agent 的请求。",
    allowSessionAndDenyTitle: "允许、本会话允许和拒绝",
    revokeUnsaved: "已经收回，但没能保存，重启浮屿后可能恢复。请检查磁盘空间和权限后再收回一次。",
    allowSessionAndDenyDesc: "手机上能让 Claude Code 和 Qoder CLI 在整个会话里不再问同一件事。只限少数范围明确的命令、项目文件和只读工具，会话结束后失效。",
    confirm: "确认允许",
    cancel: "取消",
  },
  systemGrant: {
    heading: "控制这台电脑",
    readOnly: "它能看到音量、亮度、输出设备和电脑的忙闲情况，不能改。",
    granted: "已允许",
    notGranted: "未允许",
    grant: "允许",
    revoke: "收回",
    revokeAll: "全部收回",
    modalTitle: (name, scope) => `允许「${name}」${scope}`,
    riskWarning: "允许后，它不用再问就能这样操作这台电脑。只在你信任它时允许；每次操作都有记录，随时可以收回。",
    confirm: "确认允许",
    cancel: "取消",
    auditHeading: "最近的操作",
    outcomes: {
      succeeded: "已执行",
      denied: "没允许，已拦下",
      rateLimited: "太频繁，已拦下",
      failed: "执行失败",
      screenLocked: "锁屏中，已拦下",
      restrictedApp: "受保护的应用，已拦下",
      stopped: "你点过停止，已拦下",
      stale: "界面已变，未执行",
    },
    scopes: {
      audio: {
        title: "调节声音",
        description: "调系统音量、静音、换输出设备。",
      },
      display: {
        title: "调节屏幕亮度",
        description: "调这台电脑和支持调节的外接显示器的亮度。",
      },
      power: {
        title: "控制睡眠和锁屏",
        description: "让电脑暂时不睡眠，或者锁屏、睡眠、关掉屏幕。插件停用后不再阻止睡眠。",
      },
      apps: {
        title: "打开应用、整理内存",
        description: "打开电脑上装好的应用，整理后台应用占用的内存。",
      },
      radio: {
        title: "开关蓝牙和 Wi-Fi",
        description: "打开或关掉电脑的蓝牙和 Wi-Fi。",
      },
      input: {
        title: "替你打字和按键",
        description: "往你正在用的应用里打字、按键。锁屏时、在密码管理器和系统授权窗口里不行；点「停止」桌面操控也会让它暂停。",
      },
      computer: {
        title: "桌面操控",
        description: "替你点击、填写其他应用窗口里的按钮和输入框。锁屏时、在密码管理器和系统授权窗口里不行。",
      },
      "windows-read": {
        title: "读取窗口列表（实验）",
        description: "看到你打开了哪些窗口：标题、是哪个应用、在屏幕什么位置。不含浮屿自己和系统的窗口。",
      },
      "windows-write": {
        title: "移动和分屏窗口（实验）",
        description: "把其他应用的窗口切到前面、移动、改大小、最小化或摆成半屏。要同时允许「读取窗口列表」。",
      },
      "capture-screen": {
        title: "截取屏幕",
        description: "拍下屏幕或某个窗口上的画面，可能包含你正在看的内容。锁屏时不行。",
      },
      "drag-files": {
        title: "把文件拖到其他应用",
        description: "让你从插件里拖出文件，放进其他应用或文件夹，一次最多 20 个。",
      },
      biometrics: {
        title: "生物识别验证（Touch ID）",
        description: "系统通过指纹或登录密码确认身份。验证框会标明插件 ID 和名称，插件只收到验证结果。",
      },
      "agents-transcript": {
        title: "读取 AI 会话内容",
        description: "读取本机 AI 编程助手的完整对话：你的提问、AI 的回复、运行的命令和输出。常见的密钥会打码，其余内容原样可见。会话列表里的标题、工作目录和最后回复也靠它才能看到。",
      },
      "clipboard-read": {
        title: "读取剪贴板历史",
        description: "读取最近复制的文字和图片。判成密钥或带隐私标记的条目只给打码预览，其余内容原样可见。",
      },
    },
  },
  pointerGrant: zhPointerGrant,
  grantPrompt: zhGrantPrompt,
  mcpGrant: {
    heading: "可调用的 MCP 服务器",
    hint: "它想调用 AI 服务里的 MCP 服务器，只能看到、用到你在这里打开的。每次调用都有记录，不记具体内容。",
    empty: "还没有 MCP 服务器，可以到「AI 服务」里添加或导入。",
    off: "已在 AI 服务里关闭",
    toggle: (name) => `允许调用 ${name}`,
    revokeAll: "全部关闭",
    auditHeading: "最近调用",
    outcomes: { succeeded: "成功", toolError: "工具报错", failed: "失败", denied: "被拒" },
  },
  selectionGrant: zhSelectionGrant,
  desktopWidgetsGrant: zhDesktopWidgetsGrant,
  shellOpen: zhShellOpen,
  notifications: zhPluginNotifications,
  mobileGrant: zhMobileGrant,
};

export const en: SettingsPluginHostText = {
  startingSlow: "Plugins are starting, slower than usual. It can take a few minutes on a busy computer; Fuyu retries by itself if they get stuck.",
  page: enPage,
  marketPage: enMarket,
  searchPlaceholder: "Search plugin name, ID or notes…",
  noMatches: "No matching plugins.",
  closeDetail: "Close",
  clearSearch: "Clear search",
  stateCol: "State",
  builtinSummaries: {
    todos: "To-dos, daily notes and archive; provides todos/v1",
    calendar: "Schedule view and pre-meeting countdown; provides calendar/v1",
    music: "Media controls, cover tint and synced lyrics; provides media/v1",
    clipboard: "Clipboard history, popup and Space preview; provides clipboard/v1",
    screenshot: "Region capture, pinned screenshots and screen recording shortcuts; provides screenshot.actions/v1",
    "file-shelf": "Drop files onto the island to hold, drag out or open; provides file-shelf/v1",
    translation: "Selection translation, popup window and island translation page",
    "ai-services": "Model settings, API keys and AI/translation services; provides ai/v1 and translator/v1",
    "voice-input": "Hold shortcut to transcribe speech into to-dos or notes",
    timer: "Countdown, pomodoro and break reminders; provides timers/v1",
    agents: "AI agent session status, tool approvals and remote links; provides agents/v1",
    "session-ring": "Segmented session ring on the collapsed bar; reads AI Agent sessions",
    "claude-usage": "Dual usage rings on the collapsed bar (Claude, Codex, GLM, Kimi)",
    "cc-connect": "Settings under Notifications → AI Agent",
    "ssh-tunnel": "Settings under AI Agent → SSH remote; Windows only",
    "local-api": "Settings under General → Local API; answers 503 when target plugin is off",
    "center-pattern": "Center eye animation and pets that react to AI Agent states",
    messages: "QQ, WeChat and mail alerts",
    "app-notices": "Shows Windows notifications from apps you tick on the island; off by default",
    "device-events": "Headphone, low battery and power alerts on the collapsed island",
    "system-levels": "Volume and brightness popups on the collapsed island or notch",
    "caps-lock": "Shows Caps Lock on or off on the island, with a badge while on",
    "device-use": "Camera and microphone indicator on the collapsed bar",
    search: "One shortcut opens a search box on the island for apps, files, plugin commands, clipboard and to-dos; provides search/v1",
    ask: "One shortcut asks AI on the island with the model from AI services, with follow-ups and saving to to-dos or notes; off by default, provides ask/v1",
    "text-actions": "Select text and press a shortcut for translate, explain, summarize, rewrite, save as to-do, search and actions from plugins on the island; off by default, provides text-actions/v1",
    actions: "Runs your actions: step files without code, in clipboard Ctrl+K, the selection bar and shortcuts; provides actions/v1",
    "theme-market": "Browse, preview and apply community themes or save as presets",
    "desktop-widgets": "Place multi-monitor widget canvases on the desktop layer with custom styles and backdrops",
    "daily-widgets": "Today, pomodoro, streak, focus stats, habits, water, notes, countdowns, world clock, sun and year progress widgets",
    "system-widgets": "CPU, memory, battery, network and quick launcher widgets plus collapsed bar clock and battery",
    "peripheral-battery": "Bluetooth peripheral battery readouts on the bar and panel with low-battery alerts",
    sync: "Sync to-dos, clipboard items and settings across devices via folder, WebDAV or LAN",
    "plugin-kernel": "Resident plugin kernel and L0 system primitive services (context, canvas, media, windows, capture, OCR and drag)",
    updater: "Background update checks and in-app installation",
  },
  builtinOffNotes: {
    "cc-connect": "Off also stops cc-connect phone push",
    "ssh-tunnel": "Off ends reverse tunnels",
  },
  builtinNames: {
    todos: "To-dos",
    calendar: "Calendar",
    music: "Music and lyrics",
    clipboard: "Clipboard",
    screenshot: "Screenshots and recording",
    "file-shelf": "File shelf",
    translation: "Quick translation",
    "ai-services": "AI services",
    "voice-input": "Voice input",
    timer: "Timer",
    agents: "AI agents",
    "session-ring": "Session ring",
    "claude-usage": "Claude usage",
    "cc-connect": "cc-connect phone link",
    "ssh-tunnel": "SSH proxy tunnel",
    "local-api": "Local API",
    "center-pattern": "Center pattern",
    messages: "Messages",
    "app-notices": "Other apps' notifications",
    "device-events": "Device alerts",
    "system-levels": "Volume and brightness",
    "caps-lock": "Caps Lock",
    "device-use": "Camera and mic in use",
    search: "Search everything",
    ask: "Quick ask",
    "text-actions": "Selection actions",
    actions: "Actions",
    "theme-market": "Theme market",
    "desktop-widgets": "Desktop widgets",
    "daily-widgets": "Daily widgets",
    "system-widgets": "System widgets",
    "peripheral-battery": "Peripheral battery",
    sync: "Sync",
    "plugin-kernel": "System primitives",
    updater: "Updates",
  },
  memoryShort: "Memory",
  memoryTitles: { "private-working-set": "Memory (private working set)", "phys-footprint": "Memory (phys_footprint)", rss: "Memory (working set)" },
  memoryNotes: {
    "private-working-set": "Same measure as Task Manager's Memory column; pages shared with other processes are left out.",
    "phys-footprint": "Same measure as Activity Monitor's Memory column.",
    rss: "Resident memory the plugin process reports for itself. It includes shared pages, so it reads higher than what it really uses.",
  },
  hostCpu: "CPU so far",
  uptime: "Up for",
  safeModes: { "third-party": "Third-party plugins off", foundation: "Shell and foundations only", minimal: "Essentials only" },
  devMode: "Dev mode (hot reload)",
  states: {
    running: "Running",
    waiting: "Waiting",
    failed: "Failed",
    disabled: "Off",
    "auto-disabled": "Turned off",
    "safe-mode": "Held by safe mode",
    bisect: "Held by bisect",
    loading: "Loading",
    stopped: "Stopped",
    unloading: "Stopping",
    dormant: "Loads when needed",
  },
  waitingFor: (services) => `Waiting for: ${services}`,
  waitingReasons: {
    noProvider: (service) => `No plugin provides ${service}`,
    providerInactive: (service, provider, state) => `${provider} provides ${service}, but it is ${state.toLowerCase()}`,
    providerStarting: (service, provider) => `${provider} is starting to provide ${service}`,
  },
  serviceReplacedBy: (service, by) => `Service ${service} is replaced by ${by}`,
  serviceYielded: (service) => `Yielded service ${service}`,
  undeclaredBadge: (items) => `Undeclared in manifest: ${items}`,
  bisect: {
    testing: (step, count, ids) => `Step ${step}: Temporarily turned off ${count} plugin(s) (${ids}). Is the problem gone?`,
    fixed: "Problem is gone",
    stillBroken: "Still happening",
    found: (name) => `The problem comes from ${name}; it stays off for now`,
    clear: "The problem stayed with your plugins off, so they are not the cause; all are back on.",
    restore: "Finish & restore all",
  },
  autoDisabled: (errors, seconds) => `${errors} errors within ${seconds} s, so it's off until Fuyu starts again. Your switch is unchanged.`,
  heldBySafeMode: (mode) => `Not started in safe mode (${mode}).`,
  cpu: "CPU",
  calls: (count) => `${count} ${count === 1 ? "call" : "calls"}`,
  apply: "Start time",
  timers: "Timers",
  listeners: "Listeners",
  services: "Services",
  clients: "UI files",
  resourcesCol: "Resources",
  errors: "Errors",
  schemaForm: {
    heading: "Plugin settings",
    resetBtn: "Reset defaults",
    resettingBtn: "Resetting…",
    addItem: "Add",
    removeItem: (index) => `Remove item ${index}`,
    itemLabel: (index) => `Item ${index}`,
    emptyList: "Nothing here yet",
    chooseFile: "Choose file…",
    chooseFolder: "Choose folder…",
    noPath: "None chosen",
    secretSaved: "Saved",
    secretUnset: "Not set",
    secretPlaceholder: "Enter a new value",
    secretSave: "Save",
    clear: "Clear",
    unreadable: "This plugin's settings file cannot be read right now; another program may be using it. Your settings were not changed. Try again in a moment.",
    damaged: "This plugin's settings file is damaged and there is no usable backup. The damaged file is kept in the plugin's data folder. Reset to defaults, then turn the plugin off and on again.",
  },
  windowRules: {
    heading: "Separate windows",
    openCount: (count) => `${count} open ${count === 1 ? "window" : "windows"}`,
    disallowAlwaysOnTop: "Disallow always on top",
    disallowAlwaysOnTopHint: "Prevent this plugin's windows from staying above other apps",
    disallowClickThrough: "Disallow click-through",
    disallowClickThroughHint: "Prevent this plugin from making windows ignore mouse clicks",
    hideAll: "Hide all windows",
    hideAllHint: "Immediately hide and keep all windows from this plugin hidden",
  },
  approvalGrant: {
    heading: "Handle agent approvals",
    readOnly: "It can see what agents are waiting for you to approve, but cannot allow or deny it for you.",
    statusLabel: "Decide for you",
    none: "Not allowed",
    denyOnly: "Deny only",
    allowAndDeny: "Allow and deny",
    allowSessionAndDeny: "Allow, session allow and deny",
    grant: "Allow",
    change: "Change level",
    revoke: "Take back",
    modalTitle: (name) => `Allow "${name}" to handle agent approvals`,
    riskWarning: "Risk warning: letting a plugin allow a request has the same effect as you approving the agent's commands and file changes yourself. Only enable single or session-wide allow for plugins you fully trust.",
    denyOnlyTitle: "Deny only (recommended)",
    denyOnlyDesc: "Only lets this plugin block or deny risky requests; attempts to allow are rejected.",
    allowAndDenyTitle: "Allow and deny",
    allowAndDenyDesc: "Lets this plugin approve or deny agent tool and command requests one at a time (up to 5 per 10 seconds).",
    allowSessionAndDenyTitle: "Allow, allow for session and deny",
    revokeUnsaved: "Taken back, but it could not be saved and may return after Fuyu restarts. Check disk space and permissions, then take it back again.",
    allowSessionAndDenyDesc: "Lets your phone stop Claude Code and Qoder CLI asking about the same thing for the rest of the session. Limited to a short list of commands, project files and read-only tools; ends with the session.",
    confirm: "Allow",
    cancel: "Cancel",
  },
  systemGrant: {
    heading: "Control this computer",
    readOnly: "It can see the volume, brightness, output devices and how busy the computer is, but change none of it.",
    granted: "Allowed",
    notGranted: "Not allowed",
    grant: "Allow",
    revoke: "Take back",
    revokeAll: "Take back all",
    modalTitle: (name, scope) => `Allow "${name}": ${scope}`,
    riskWarning: "Once allowed, it can do this to your computer without asking again. Allow it only if you trust the plugin; every action is recorded and you can take it back anytime.",
    confirm: "Allow",
    cancel: "Cancel",
    auditHeading: "Recent actions",
    outcomes: {
      succeeded: "Executed",
      denied: "Blocked (not allowed)",
      rateLimited: "Rate limited",
      failed: "Failed",
      screenLocked: "Blocked (screen locked)",
      restrictedApp: "Blocked (protected app)",
      stopped: "Blocked (stopped)",
      stale: "Not run (screen changed)",
    },
    scopes: {
      audio: {
        title: "Control sound",
        description: "Change the volume, mute, and switch the output device.",
      },
      display: {
        title: "Change screen brightness",
        description: "Change the brightness of this computer and of external displays that support it.",
      },
      power: {
        title: "Control sleep and lock",
        description: "Keep the computer awake, lock it, put it to sleep or turn the screens off. It stops keeping the computer awake when the plugin stops.",
      },
      apps: {
        title: "Open apps and tidy memory",
        description: "Open apps installed on this computer, and trim the memory background apps hold.",
      },
      radio: {
        title: "Switch Bluetooth and Wi-Fi",
        description: "Turn the computer's Bluetooth and Wi-Fi on or off.",
      },
      input: {
        title: "Type for you",
        description: "Type and press keys in the app you are using. Never while the screen is locked, or in password managers and system sign-in prompts; stopping desktop control pauses it too.",
      },
      computer: {
        title: "Desktop control",
        description: "Click buttons and fill in fields in other apps' windows for you. Never while the screen is locked, or in password managers and system prompts.",
      },
      "windows-read": {
        title: "Read the window list (experimental)",
        description: "See which windows you have open: their titles, apps and positions. Fuyu's own and system windows are left out.",
      },
      "windows-write": {
        title: "Move and snap windows (experimental)",
        description: "Bring other apps' windows to the front, move, resize, minimize or snap them. Needs \"Read the window list\" too.",
      },
      "capture-screen": {
        title: "Capture the screen",
        description: "Take pictures of the screen or a window, which may include what you are looking at. Never while the screen is locked.",
      },
      "drag-files": {
        title: "Drag files to other apps",
        description: "Lets you drag files out of the plugin into other apps or folders, up to 20 at a time.",
      },
      biometrics: {
        title: "Biometric verification (Touch ID)",
        description: "The system verifies your fingerprint or login password and shows the plugin ID and name. The plugin receives only the result.",
      },
      "agents-transcript": {
        title: "Read AI conversations",
        description: "Read the full conversations of the AI coding assistants on this computer: your prompts, the replies, the commands they ran and their output. Common secrets are masked; everything else is visible. It also gates the titles, working folders and last replies in the session list.",
      },
      "clipboard-read": {
        title: "Read clipboard history",
        description: "Read the text and images you copied recently. Entries that look like secrets or are marked private only show a masked preview; everything else is visible.",
      },
    },
  },
  pointerGrant: enPointerGrant,
  grantPrompt: enGrantPrompt,
  mcpGrant: {
    heading: "MCP servers it may call",
    hint: "It wants to call the MCP servers in AI services, and can see and use only the ones switched on here. Every call is recorded, without its contents.",
    empty: "No MCP servers yet; add or import them under AI services.",
    off: "Turned off under AI services",
    toggle: (name) => `Allow calling ${name}`,
    revokeAll: "Turn all off",
    auditHeading: "Recent calls",
    outcomes: { succeeded: "Succeeded", toolError: "Tool error", failed: "Failed", denied: "Denied" },
  },
  selectionGrant: enSelectionGrant,
  desktopWidgetsGrant: enDesktopWidgetsGrant,
  shellOpen: enShellOpen,
  notifications: enPluginNotifications,
  mobileGrant: enMobileGrant,
};
