export type SettingsCategoriesText = {
  label: string;
  search: {
    placeholder: string;
    clear: string;
    empty: string;
  };
  whatsNew: {
    badge: string;
    label: string;
    query: string;
    markAllRead: string;
  };
  expand: (group: string) => string;
  collapse: (group: string) => string;
  backTo: (page: string) => string;
  keywords: Record<
    | "overview" | "changed" | "general" | "generalNetwork" | "generalData" | "generalSync" | "generalApi" | "musicLyrics" | "musicLyricsStyle" | "clipboardHistory" | "clipboardSnippets" | "screenshotRecord" | "behavior" | "behaviorMotion" | "behaviorTuck" | "behaviorPower" | "noticeCenter" | "behaviorAlerts" | "timerAlerts" | "shortcutsIsland" | "shortcutsReference" | "aiServices" | "appearance" | "islandLayout" | "islandPanel" | "islandDisplay" | "sideDocks" | "theme" | "themeStyle" | "shortcuts" | "todos" | "todosReminders" | "todosArchive" | "calendar" | "music" | "translation" | "clipboard"
    | "shelf" | "screenshot" | "messages" | "messagesIm" | "agents" | "agentAppearance" | "agentSessions" | "agentRings" | "agentRemote" | "agentAlerts" | "sounds" | "agentPush" | "agentApprovals" | "agentConnect" | "agentNoticeLook" | "calendarAlerts" | "voiceInput" | "timer"
    | "pluginsV3" | "pluginSettings" | "pluginMarket" | "actions" | "pluginDiagnostics" | "about" | "aboutChangelog" | "aboutPlugins" | "aboutHelp" | "aboutContributors",
    string
  >;
  entries: Record<"general" | "islandLayout" | "noticeCenter" | "shortcuts" | "todos" | "music" | "clipboard" | "screenshot" | "translation" | "agents" | "pluginsV3" | "about", string>;
  tabs: Record<
    | "general" | "generalNetwork" | "generalData" | "generalSync" | "generalApi" | "theme" | "themeStyle" | "islandLayout" | "islandPanel" | "appearance" | "islandDisplay" | "behavior" | "behaviorMotion" | "behaviorTuck" | "behaviorPower" | "sideDocks"
    | "noticeCenter" | "agentNoticeLook" | "sounds" | "agentPush" | "shortcuts" | "shortcutsIsland" | "shortcutsReference" | "todos" | "todosArchive" | "music" | "musicLyrics" | "musicLyricsStyle" | "clipboard" | "clipboardHistory" | "clipboardSnippets"
    | "screenshot" | "screenshotRecord" | "translation" | "voiceInput" | "agents" | "agentConnect" | "agentApprovals" | "agentAppearance" | "agentSessions" | "agentRings" | "agentRemote"
    | "pluginsV3" | "pluginSettings" | "pluginMarket" | "actions" | "pluginDiagnostics" | "about" | "aboutChangelog" | "aboutPlugins" | "aboutHelp" | "aboutContributors",
    string
  >;
  sections: Record<"theme" | "islandLayout" | "appearance" | "behavior" | "agents" | "agentAppearance", string>;
  groups: {
    basics: string;
    features: string;
    agents: string;
    extensions: string;
  };
  overview: string;
  changed: string;
  general: string;
  generalNetwork: string;
  generalData: string;
  generalSync: string;
  generalApi: string;
  behavior: string;
  behaviorMotion: string;
  behaviorTuck: string;
  behaviorPower: string;
  noticeCenter: string;
  behaviorAlerts: string;
  timerAlerts: string;
  timer: string;
  shortcutsIsland: string;
  shortcutsReference: string;
  aiServices: string;
  todosReminders: string;
  todosArchive: string;
  musicLyrics: string;
  musicLyricsStyle: string;
  clipboardHistory: string;
  clipboardSnippets: string;
  screenshotRecord: string;
  appearance: string;
  islandLayout: string;
  islandPanel: string;
  islandDisplay: string;
  sideDocks: string;
  theme: string;
  themeStyle: string;
  shortcuts: string;
  messages: string;
  messagesIm: string;
  mail: string;
  todos: string;
  music: string;
  clipboard: string;
  translation: string;
  shelf: string;
  screenshot: string;
  voiceInput: string;
  calendar: string;
  agents: string;
  agentAppearance: string;
  agentSessions: string;
  agentRings: string;
  agentRemote: string;
  agentAlerts: string;
  agentNoticeLook: string;
  calendarAlerts: string;
  sounds: string;
  agentPush: string;
  agentApprovals: string;
  agentConnect: string;
  pluginsV3: string;
  pluginSettings: string;
  pluginMarket: string;
  actions: string;
  pluginDiagnostics: string;
  about: string;
  aboutChangelog: string;
  aboutPlugins: string;
  aboutHelp: string;
  aboutContributors: string;
};

export const zhCN: SettingsCategoriesText = {
  label: "设置分类",
  search: {
    placeholder: "搜索设置",
    clear: "清除搜索",
    empty: "没有匹配的设置",
  },
  whatsNew: {
    badge: "NEW",
    label: "本版新增",
    query: "本版新增",
    markAllRead: "全部标为已读",
  },
  expand: (group) => `展开「${group}」`,
  collapse: (group) => `折叠「${group}」`,
  backTo: (page) => `返回「${page}」`,
  keywords: {
    overview: "概览 开始 新手 入门 常用 功能 开启 关闭 启用",
    changed: "改过 修改过 恢复默认 默认值 重置 还原 初始",
    general: "开机 自启 登录 语言 托盘 菜单栏 权限 桌面形态 关闭岛 关掉灵动岛 隐藏岛 不显示岛 系统通知",
    generalNetwork: "网络 代理 proxy VPN 梯子 端口 GitHub 加速 镜像 站点 测速 下载慢 连不上",
    generalData: "数据 文件夹 备份 恢复 导出 导入 迁移",
    generalSync: "跨设备 同步 云盘 网盘 OneDrive iCloud 坚果云 Syncthing NAS 设备 合并 同步通道 同步文件夹 WebDAV 端到端加密 同步内容 换电脑",
    generalApi: "本机接口 本地接口 Local API 令牌 端口 HTTP 脚本 开发者 curl",
    behavior: "行为 展开 悬停 收起 滚轮 切换页面",
    behaviorMotion: "动画 动效 开合 回弹 速度 换页 切换 悬停 触控板 震动 太慢 太快 卡",
    behaviorTuck: "贴边 隐藏 从不 闲置 闲着就收 全屏 最大化 浏览器 指定软件 露出 最小化 托盘 菜单栏 不收起 待办时不收起 Agent 在等你时不收起 音乐播放中不收起 未读消息时不收起 隐身提示 提示颜色 自选颜色 提示呼吸",
    behaviorPower: "全屏 游戏 视频 勿扰 免打扰 关闭通知 安静 按应用 省电 电池 性能 低功耗 行为",
    noticeCenter: "通知 提醒 消息 总览 暂停提醒 勿扰 关闭通知 免打扰 来源 声音 手机 静音",
    behaviorAlerts: "系统提示 音量 亮度 耳机 蓝牙 电量 外设 鼠标 键盘 电源 充电 摄像头 麦克风 隐私",
    timerAlerts: "计时与休息 响铃 声音 休息 提醒 久坐 护眼",
    timer: "计时器 倒计时 番茄钟 秒表 闹钟 定时 布局 快捷键",
    musicLyrics: "歌词 来源 文件夹 LRC 在线 酷狗 网易云 提前 推后",
    musicLyricsStyle: "歌词 样式 逐字 高亮 发光 颜色 卡拉OK",
    clipboardHistory: "记录 图片 文件 密码 密钥 排除 条数 清理 OCR 导入 导出 备份 迁移 链接 书签 网址 网站 图标",
    clipboardSnippets: "常用语 短语 提示词 AI",
    screenshotRecord: "录屏 录制 GIF MP4 帧率 画质 声音 麦克风",
    shortcutsIsland: "岛上 按键 翻页 页面切换",
    shortcutsReference: "速查 Esc 拖动 审批",
    aiServices: "AI 大模型 模型 服务商 密钥 API Key DeepSeek 火山方舟 通义千问 Kimi 硅基流动 OpenAI 自定义接口 Ollama LM Studio 本机模型 本地模型 看图 翻译服务 快问 划词",
    appearance: "外观 位置 显示器 屏幕 尺寸 大小 缩放 面板高度 形态 刘海",
    islandLayout: "岛屿布局 收起条 项目 排序 左侧 右侧 小面板 中心图案 宠物 眼睛 状态灯 会话环 用量环 样式 剩余待办",
    islandPanel: "展开 面板 页面 顺序 隐藏 图标 小组件 尺寸 布局 模板",
    islandDisplay: "显示内容 标题 +N 刘海 外框 内圈 两侧最宽",
    sideDocks: "侧边翼 侧边 边栏 左侧 右侧 抽屉 拖拽 分流 把手 圆角 自动展开 快捷条",
    theme: "外观 换肤 夜间模式 黑夜 暗色 主题 颜色 背景 浅色 深色 配色 强调色 亮点 文字 我的主题 预设 样式 导入 导出 保存 主题市场 皮肤 下载 应用 分享",
    themeStyle: "风格 经典 像素 透明 不透明度 整体不透明度 闲置 变淡 鼠标穿透 点击穿透 字体 圆角 超椭圆 液态玻璃 折射 流光 模糊 高光 颜色 1 颜色 2 颜色 3 自定义颜色",
    shortcuts: "按键 组合键 热键 全局 上下层 置顶 最前 退到后面",
    todos: "任务 待办 项目 标签 排序 录入 优先级 专注 快捷键",
    todosReminders: "待办 提醒 到点 到期 提前 临期 逾期 强提醒 弱提醒 收尾",
    todosArchive: "待办 笔记 归档 跨天 顺延 保存路径 文件夹 导出 Markdown 本周小结",
    calendar: "日程 会议 倒计时 提醒 CalDAV ICS 订阅 节假日 日历来源",
    music: "歌词 媒体 播放 波形 酷狗 网易云 居中 对齐",
    translation: "翻译服务 语言",
    clipboard: "复制 粘贴 历史 图片",
    shelf: "文件 拖放 拖拽 清理",
    screenshot: "截屏 截图 快捷键 选区 放大镜 取色 全屏",
    voiceInput: "语音 说话 听写 麦克风 转文字 识别 模型",
    messages: "消息提醒 提醒方式 横幅 面板 预览 验证码",
    messagesIm: "消息 来源 QQ 微信 邮箱 邮件 IMAP 授权码 通知 聊天 布局",
    agents: "钩子与代理 连接 接入 Claude Code Codex 钩子 hook 安装 修复 状态灯 启用 代理 提供方 Cursor Gemini OpenCode WorkBuddy Antigravity DeepSeek Qoder CodeBuddy Qwen TRAE ZCode Kimi MiMo Grok Copilot Droid pi",
    agentAppearance: "会话显示 会话标题 状态灯 收起条 岛上显示 外观",
    agentSessions: "会话 卡片 列表 隐藏会话 筛选 子会话",
    agentRings: "用量 用量环 会话环 额度 GLM Kimi Anthropic",
    agentRemote: "SSH 远程 服务器 主机 其他电脑 隧道 代理 转发 端口",
    agentAlerts: "事件总表 弹出 提醒 通知 事件 声音 手机 推送 每件事 等待你确认或回答时 会话完成时 会话出错时 开始新一轮时 会话开始 任务完成 任务出错 需要审批 需要回答 发出消息 上下文快满 闲置等你 额度提醒 额度快用完 额度已刷新 完成一轮时 出错时",
    agentNoticeLook: "通知的样子 通知 样式 停留 关闭 正文 Markdown 滚动条 审批按钮 刘海",
    calendarAlerts: "会前 倒计时 强提醒 强提醒提前量 横幅 加入会议 调休 放假 会议域名 收起条",
    sounds: "音效 声音包 提示音",
    agentPush: "推送与机器人 手机推送 Bark cc-connect 机器人 飞书",
    agentApprovals: "批准 允许 拒绝 权限 提问 回答 审批",
    agentConnect: "连接与扩展 回复状态标记 编辑器扩展 VS Code Cursor 连接",
    pluginsV3: "插件 已安装 扩展 启用 停用 卸载 重启 出错 设置 权限 命令 快捷键 更新 从文件安装 .fuyu",
    pluginSettings: "插件设置 已安装 插件 配置 选项 偏好 待设置 恢复默认",
    pluginMarket: "插件市场 扩展 下载 安装 更新 官方 第三方 浏览 .fuyu",
    actions: "动作 自动化 步骤 模板 搜索 网站 复制 AI 命令 快捷键 .fuyuaction .fuyu-action",
    pluginDiagnostics: "内存监控 插件监控 监控 内存占用 吃内存 运行监控 运行诊断 插件进程 内存 CPU 占用 出错 安全模式 运行环境 Node 排查 二分 卡顿",
    about: "版本 更新 检查更新 测试版 通道 官网 反馈 Star 重置 退出",
    aboutChangelog: "更新日志 版本历史 发行说明 新功能",
    aboutPlugins: "插件系统 插件怎么运行 内置功能 安全 权限 签名 沙箱 安全模式 开发插件 写插件 脚手架 tauri-cordis",
    aboutHelp: "客服 联系 帮助 新手引导 诊断 交流群 微信群 QQ群 用户群",
    aboutContributors: "贡献者 致谢 鸣谢 社区 群友 开源 浮屿群岛 片尾字幕 时间线 卡片墙",
  },
  entries: {
    general: "通用",
    islandLayout: "岛",
    noticeCenter: "通知中心",
    shortcuts: "快捷键",
    todos: "待办",
    music: "音乐",
    clipboard: "剪贴板",
    screenshot: "截图",
    translation: "翻译与语音",
    agents: "AI Agent",
    pluginsV3: "插件",
    about: "关于",
  },
  tabs: {
    general: "启动与托盘",
    generalNetwork: "网络",
    generalData: "数据与备份",
    generalSync: "跨设备同步",
    generalApi: "本机接口",
    theme: "主题与配色",
    themeStyle: "材质与圆角",
    islandLayout: "收起的岛",
    islandPanel: "展开的面板",
    appearance: "位置与尺寸",
    islandDisplay: "显示与刘海",
    behavior: "展开与收起",
    behaviorMotion: "动画",
    behaviorTuck: "贴边隐藏",
    behaviorPower: "全屏与省电",
    sideDocks: "侧边翼",
    noticeCenter: "总览",
    agentNoticeLook: "Agent 通知样子",
    sounds: "Agent 声音",
    agentPush: "手机推送",
    shortcuts: "全局",
    shortcutsIsland: "岛上",
    shortcutsReference: "速查表",
    todos: "任务",
    todosArchive: "归档与保存",
    music: "岛上显示",
    musicLyrics: "歌词来源",
    musicLyricsStyle: "歌词样式",
    clipboard: "打开与粘贴",
    clipboardHistory: "记录与链接",
    clipboardSnippets: "常用语与提示词",
    screenshot: "截图",
    screenshotRecord: "录屏",
    translation: "翻译",
    voiceInput: "语音输入",
    agents: "连接状态",
    agentConnect: "编辑器与标记",
    agentApprovals: "审批",
    agentAppearance: "状态灯与标题",
    agentSessions: "会话列表",
    agentRings: "用量与会话环",
    agentRemote: "SSH 远程",
    pluginsV3: "已安装",
    pluginSettings: "插件设置",
    pluginMarket: "市场",
    actions: "动作",
    pluginDiagnostics: "内存监控",
    about: "概览",
    aboutChangelog: "更新日志",
    aboutPlugins: "插件系统",
    aboutHelp: "帮助和交流群",
    aboutContributors: "贡献者",
  },
  sections: {
    theme: "样子",
    islandLayout: "布局",
    appearance: "位置与尺寸",
    behavior: "展开与贴边",
    agents: "连接与审批",
    agentAppearance: "岛上显示",
  },
  groups: {
    basics: "基础",
    features: "功能",
    agents: "智能与扩展",
    extensions: "智能与扩展",
  },
  overview: "概览",
  changed: "我改过的",
  general: "通用",
  generalNetwork: "网络",
  generalData: "数据与备份",
  generalSync: "跨设备同步",
  generalApi: "本机接口",
  behavior: "展开与收起",
  behaviorMotion: "动画",
  behaviorTuck: "贴边隐藏",
  behaviorPower: "全屏与省电",
  noticeCenter: "通知中心",
  behaviorAlerts: "系统提示",
  timerAlerts: "计时与休息",
  timer: "计时器",
  shortcutsIsland: "岛上按键",
  shortcutsReference: "按键速查表",
  aiServices: "AI 服务",
  todosReminders: "待办提醒",
  todosArchive: "归档与保存",
  musicLyrics: "歌词来源",
  musicLyricsStyle: "歌词样式",
  clipboardHistory: "记录与链接",
  clipboardSnippets: "常用语与提示词",
  screenshotRecord: "录屏",
  appearance: "位置与尺寸",
  islandLayout: "收起的岛",
  islandPanel: "展开的面板",
  islandDisplay: "显示与刘海",
  sideDocks: "侧边翼",
  theme: "主题与配色",
  themeStyle: "材质与圆角",
  shortcuts: "快捷键",
  messages: "消息提醒",
  messagesIm: "消息",
  mail: "邮箱",
  todos: "待办",
  music: "音乐",
  clipboard: "剪贴板",
  translation: "翻译",
  shelf: "文件中转",
  screenshot: "截图",
  voiceInput: "语音输入",
  calendar: "日历",
  agents: "连接状态",
  agentAppearance: "状态灯与标题",
  agentSessions: "会话列表",
  agentRings: "用量与会话环",
  agentRemote: "SSH 远程",
  agentAlerts: "Agent 提醒",
  agentNoticeLook: "Agent 通知样子",
  calendarAlerts: "日历提醒",
  sounds: "Agent 声音",
  agentPush: "手机推送",
  agentApprovals: "审批",
  agentConnect: "编辑器与标记",
  pluginsV3: "插件",
  pluginSettings: "插件设置",
  pluginMarket: "插件市场",
  actions: "动作",
  pluginDiagnostics: "内存监控",
  about: "关于",
  aboutChangelog: "更新日志",
  aboutPlugins: "插件系统",
  aboutHelp: "帮助和交流群",
  aboutContributors: "贡献者",
};

export const en: SettingsCategoriesText = {
  label: "Settings categories",
  search: {
    placeholder: "Search settings",
    clear: "Clear search",
    empty: "No matching settings",
  },
  whatsNew: {
    badge: "NEW",
    label: "What's new",
    query: "new",
    markAllRead: "Mark all as read",
  },
  expand: (group) => `Expand ${group}`,
  collapse: (group) => `Collapse ${group}`,
  backTo: (page) => `Back to ${page}`,
  keywords: {
    overview: "overview start beginner getting started common features turn on off enable",
    changed: "changed modified reset restore default defaults original",
    general: "startup launch login language tray menu bar permissions desktop forms turn off island hide island system notifications",
    generalNetwork: "network proxy vpn port github mirror speed test slow download cannot connect",
    generalData: "data folder backup restore export import move",
    generalSync: "cross-device sync cloud drive onedrive icloud nutstore syncthing nas devices merge transport sync folder webdav end-to-end encryption what to sync new computer",
    generalApi: "local api token port http scripts developer curl",
    behavior: "behavior expand hover collapse wheel switch page",
    behaviorMotion: "animation motion effect bounce speed page switch hover trackpad haptic too slow too fast",
    behaviorTuck: "tuck hide never idle full screen maximized browser chosen apps reveal minimise minimize tray menu bar stay out todo agent waiting music playing unread messages hidden mark hint colour color custom colour breathing",
    behaviorPower: "full screen fullscreen game video quiet do not disturb mute notifications per app power battery saver performance behavior",
    noticeCenter: "notifications alerts reminders overview mute do not disturb sources sound phone",
    behaviorAlerts: "system alerts volume brightness headphones bluetooth battery peripherals mouse keyboard charger power camera microphone privacy",
    timerAlerts: "timer and breaks alarm sound break reminder rest eye",
    timer: "timer countdown pomodoro stopwatch alarm layout shortcut",
    musicLyrics: "lyrics sources folder lrc online kugou netease offset",
    musicLyricsStyle: "lyrics style karaoke highlight glow colour color",
    clipboardHistory: "record images files passwords secrets exclude limit cleanup ocr import export backup move links bookmarks url website favicon",
    clipboardSnippets: "snippets phrases prompts ai",
    screenshotRecord: "screen recording record gif mp4 frame rate quality sound microphone",
    shortcutsIsland: "island keys page switch",
    shortcutsReference: "reference sheet esc drag approval",
    aiServices: "ai llm model provider key api deepseek volcengine qwen dashscope kimi moonshot siliconflow openai custom endpoint ollama lm studio local model vision images translation service quick ask selection",
    appearance: "appearance position display monitor screen size scale panel height form notch",
    islandLayout: "island layout collapsed bar items order left right panel center pattern pet eyes status light session ring usage ring style todo count",
    islandPanel: "expanded panel pages order hide icon widgets size layout template",
    islandDisplay: "display title +N notch border ring wing width",
    sideDocks: "side docks left right edge drawer drag placement handle radius auto expand quick strip",
    theme: "appearance night mode dark mode skin themes colour color background light dark tone accent pulse ink my themes preset style import export save theme market skins download apply share",
    themeStyle: "style classic pixel opacity island opacity idle dim fade click through passthrough transparency font corner squircle liquid glass refraction flow blur specular colour 1 colour 2 colour 3 custom colours",
    shortcuts: "keys hotkey keyboard global layer topmost front back",
    todos: "tasks todos projects tags sorting entry priority focus shortcut",
    todosReminders: "todos reminders timed due ahead approaching overdue weak strong alert end of day",
    todosArchive: "todos notes archive day change carry over save folder export markdown week summary",
    calendar: "events meeting countdown reminder caldav ics subscription holidays calendar sources",
    music: "lyrics media playback waveform kugou netease center align",
    translation: "translation service language",
    clipboard: "copy paste history images",
    shelf: "files drag drop cleanup",
    screenshot: "screen capture snip region magnifier colour picker fullscreen",
    voiceInput: "voice speech dictation microphone speech to text model",
    messages: "message alerts notice style banner panel preview code",
    messagesIm: "messages sources layout qq wechat mail email imap notifications chat",
    agents: "hooks and agents connect claude code codex hooks install repair status light enable agents providers cursor gemini opencode workbuddy antigravity deepseek qoder codebuddy qwen trae zcode kimi mimo grok copilot droid pi",
    agentAppearance: "session title status light collapsed bar on the island appearance",
    agentSessions: "sessions cards list hide filter subagent",
    agentRings: "usage ring session ring quota glm kimi anthropic",
    agentRemote: "ssh remote server host other computers tunnel proxy forward port",
    agentAlerts: "events pop-up alerts notifications events sounds phone push waiting for you approval question session complete completed error failed new turn started message sent context almost full idle quota low quota reset",
    agentNoticeLook: "notice style duration close body markdown scrollbar approval buttons notch",
    calendarAlerts: "meeting countdown banner reminder lead time join holiday eve domain collapsed bar",
    sounds: "sound pack",
    agentPush: "push and bots mobile push bark cc-connect bot feishu",
    agentApprovals: "approve allow deny permission questions answer",
    agentConnect: "reply status marker editor extension vs code cursor connection",
    pluginsV3: "plugins installed extensions enable disable uninstall restart errors settings permissions commands shortcuts updates install from file .fuyu",
    pluginSettings: "plugin settings installed plugins options preferences configure setup reset defaults",
    pluginMarket: "plugin market store extensions download install update official browse .fuyu",
    actions: "actions automation steps templates search website copy ai command shortcut workflow .fuyuaction .fuyu-action",
    pluginDiagnostics: "memory monitor plugin monitor monitoring footprint diagnostics plugin process memory cpu usage errors safe mode runtime node troubleshoot bisect slow",
    about: "version updates check beta channel website feedback star reset quit",
    aboutChangelog: "changelog version history release notes what's new",
    aboutPlugins: "plugin system how plugins work built-in features safety permissions signing sandbox safe mode write a plugin develop scaffold tauri-cordis",
    aboutHelp: "support contact help onboarding guide diagnostics community group wechat qq",
    aboutContributors: "contributors credits thanks acknowledgement community open source floating isles end credits tideline wall",
  },
  entries: {
    general: "General",
    islandLayout: "Island",
    noticeCenter: "Notifications",
    shortcuts: "Shortcuts",
    todos: "Todos",
    music: "Music",
    clipboard: "Clipboard",
    screenshot: "Screenshots",
    translation: "Translation & voice",
    agents: "AI Agent",
    pluginsV3: "Plugins",
    about: "About",
  },
  tabs: {
    general: "Startup and tray",
    generalNetwork: "Network",
    generalData: "Data and backup",
    generalSync: "Cross-device sync",
    generalApi: "Local API",
    theme: "Theme and colors",
    themeStyle: "Material and corners",
    islandLayout: "Collapsed island",
    islandPanel: "Expanded panel",
    appearance: "Position and size",
    islandDisplay: "Display and notch",
    behavior: "Expand and collapse",
    behaviorMotion: "Animation",
    behaviorTuck: "Tucking",
    behaviorPower: "Full screen and power",
    sideDocks: "Side docks",
    noticeCenter: "Overview",
    agentNoticeLook: "Agent notice look",
    sounds: "Agent sounds",
    agentPush: "Phone push",
    shortcuts: "Global",
    shortcutsIsland: "On the island",
    shortcutsReference: "Reference",
    todos: "Tasks",
    todosArchive: "Archive and saving",
    music: "On the island",
    musicLyrics: "Lyrics sources",
    musicLyricsStyle: "Lyrics style",
    clipboard: "Opening and pasting",
    clipboardHistory: "Records and links",
    clipboardSnippets: "Snippets and prompts",
    screenshot: "Screenshots",
    screenshotRecord: "Recording",
    translation: "Translation",
    voiceInput: "Voice input",
    agents: "Connection status",
    agentConnect: "Editors and marker",
    agentApprovals: "Approvals",
    agentAppearance: "Light and title",
    agentSessions: "Session list",
    agentRings: "Usage and session rings",
    agentRemote: "SSH remote",
    pluginsV3: "Installed",
    pluginSettings: "Plugin settings",
    pluginMarket: "Market",
    actions: "Actions",
    pluginDiagnostics: "Memory monitor",
    about: "Overview",
    aboutChangelog: "Changelog",
    aboutPlugins: "Plugin system",
    aboutHelp: "Help & community",
    aboutContributors: "Contributors",
  },
  sections: {
    theme: "Look",
    islandLayout: "Layout",
    appearance: "Position and size",
    behavior: "Opening and tucking",
    agents: "Connection and approvals",
    agentAppearance: "On the island",
  },
  groups: {
    basics: "Basics",
    features: "Features",
    agents: "AI & extensions",
    extensions: "AI & extensions",
  },
  overview: "Overview",
  changed: "Changed by me",
  general: "General",
  generalNetwork: "Network",
  generalData: "Data and backup",
  generalSync: "Cross-device sync",
  generalApi: "Local API",
  behavior: "Expand and collapse",
  behaviorMotion: "Animation",
  behaviorTuck: "Tucking",
  behaviorPower: "Full screen and power",
  noticeCenter: "Notifications",
  behaviorAlerts: "System alerts",
  timerAlerts: "Timer and breaks",
  timer: "Timer",
  shortcutsIsland: "Island keys",
  shortcutsReference: "Key reference",
  aiServices: "AI services",
  todosReminders: "Todo reminders",
  todosArchive: "Archive and saving",
  musicLyrics: "Lyrics sources",
  musicLyricsStyle: "Lyrics style",
  clipboardHistory: "Records and links",
  clipboardSnippets: "Snippets and prompts",
  screenshotRecord: "Recording",
  appearance: "Position and size",
  islandLayout: "Collapsed island",
  islandPanel: "Expanded panel",
  islandDisplay: "Display and notch",
  sideDocks: "Side docks",
  theme: "Theme and colors",
  themeStyle: "Material and corners",
  shortcuts: "Shortcuts",
  messages: "Message alerts",
  messagesIm: "Messages",
  mail: "Mail",
  todos: "Todos",
  music: "Music",
  clipboard: "Clipboard",
  translation: "Translation",
  shelf: "File shelf",
  screenshot: "Screenshot",
  voiceInput: "Voice input",
  calendar: "Calendar",
  agents: "Connection status",
  agentAppearance: "Light and title",
  agentSessions: "Session list",
  agentRings: "Usage and session rings",
  agentRemote: "SSH remote",
  agentAlerts: "Agent alerts",
  agentNoticeLook: "Agent notice look",
  calendarAlerts: "Calendar reminders",
  sounds: "Agent sounds",
  agentPush: "Phone push",
  agentApprovals: "Approvals",
  agentConnect: "Editors and marker",
  pluginsV3: "Plugins",
  pluginSettings: "Plugin settings",
  pluginMarket: "Plugin market",
  actions: "Actions",
  pluginDiagnostics: "Memory monitor",
  about: "About",
  aboutChangelog: "Changelog",
  aboutPlugins: "Plugin system",
  aboutHelp: "Help & community",
  aboutContributors: "Contributors",
};
