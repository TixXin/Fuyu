export const SERVICE_GROUPS = [
  { slug: "services-agents", title: "AI 会话和翻译", summary: "看和控制 AI 会话、审批、提问、翻译、调 MCP 服务器。", services: { "agents/v1": "会话列表和额度", "agents.control/v1": "控制会话", "agents.transcript/v1": "会话内容", "approvals/v1": "审批", "ai/v1": "问 AI", "ask/v1": "快问", "translator/v1": "翻译和改写", "mcp.client/v1": "调用 MCP 服务器" } },
  { slug: "services-text", title: "剪贴板、文件和截图", summary: "剪贴板、划词、打字、文件中转、拖出文件、截图和识字。", services: { "clipboard/v1": "剪贴板", "clipboard.actions/v1": "剪贴板动作", "text-actions/v1": "划词动作条", "input/v1": "模拟打字和按键", "file-shelf/v1": "文件中转", "drag/v1": "拖出文件", "capture/v1": "截取屏幕", "ocr/v1": "识别文字和二维码", "screenshot.actions/v1": "截图后动作" } },
  { slug: "services-island", title: "岛、命令和搜索", summary: "命令、搜索、动作、消息、提醒、外观和音效。", services: { "commands/v1": "插件命令", "search/v1": "统一搜索", "actions/v1": "动作", "messages/v1": "消息", "reminders/v1": "提醒卡片", "appearance/v1": "岛的外观" } },
  { slug: "services-life", title: "待办、日程和媒体", summary: "待办、日历、计时、音乐、歌词，以及官方插件开放的数据。", services: { "todos/v1": "待办", "calendar/v1": "日历", "timers/v1": "计时", "media/v1": "正在播放", "lyrics/v1": "歌词", "fuyu.countdown/v1": "倒数日", "fuyu.pomodoro/v1": "番茄钟", "fuyu.stock/v1": "自选股", "fuyu.weather/v1": "天气", "fuyu.world-clock/v1": "世界时钟" } },
  { slug: "services-system", title: "系统控制和电脑状态", summary: "音量亮度、锁屏睡眠、前台应用、桌面操控、生物识别。大多要用户授权。", services: { "system-context/v1": "电脑现在的状态", "system-control/v1": "音量、亮度和电源", "computer-control/v1": "操控别的应用", "pointer-monitor/v1": "鼠标热区", "biometrics/v1": "Touch ID 验证", "macos-widgets/v1": "macOS 小组件", "desktop.canvas/v1": "桌面画布" } },
  { slug: "services-plugin", title: "账号、密钥和插件管理", summary: "登录账号、存密钥、插件自己的配置和存储、手机、市场。", services: { "accounts/v1": "登录账号", "secrets/v1": "密钥", "plugin-config/v1": "插件配置", "plugin-storage/v1": "插件存储", "plugin-windows/v1": "插件窗口规则", "settings.kv/v1": "设置键值", "market/v1": "插件市场", "fuyu.mobile/v1": "放到手机上", "mobile-grants/v1": "手机授权" } },
];

export const SLOT_TITLES = {
  "island.page/v1": "岛上的一页", "island.header/v1": "页头按钮", "island.collapsed/v1": "收起条", "island.collapsed-center/v1": "收起条正中",
  "island.widget/v1": "面板组件", "desktop.widget/v1": "桌面组件", "island.alert/v1": "刘海提醒", "island.notice/v1": "通知横条",
  "island.line/v1": "岛下浮条", "island.side/v1": "贴边竖条", "island.overlay/v1": "浮层", "island.runner/v1": "岛窗口的后台挂钩",
  "island.dev/v1": "调试条", "side-dock.action/v1": "侧边翼按钮", "tray-menu.card/v1": "托盘卡片", "settings.category/v1": "设置分类",
  "settings.section/v1": "设置分节", "settings.runner/v1": "设置窗口的后台挂钩", "settings.layout/v1": "设置窗口布局", "plugin-window.view/v1": "独立窗口",
};

export const SEAM_TITLES = {
  "translator.engines": "加一个翻译引擎", "lyrics.sources": "加一个歌词来源", "calendar.sources": "加一个日历来源", "agents.sources": "接入一家 AI 代理",
  "clipboard.actions": "加一个剪贴板或划词动作", "screenshot.actions": "加一个截图后动作", "messages.sources": "加一个消息来源",
  "search.sources": "加一个搜索来源", "agents.controls": "加一个会话控制适配器",
};
