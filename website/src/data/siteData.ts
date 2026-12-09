import claudeIcon from "@brands/claude-code.png";
import codexIcon from "@brands/codex.webp";
import cursorIcon from "@brands/cursor.png";
import antigravityIcon from "@brands/antigravity.png";
import workbuddyIcon from "@brands/workbuddy.svg";
import traeIcon from "@brands/trae.png";
import qwenIcon from "@brands/qwen.png";
import kimiIcon from "@brands/kimi-code.png";
import copilotIcon from "@brands/copilot.png";
import dshIcon from "@brands/dsh.png";
import qoderIcon from "@brands/qoder.png";
import codebuddyIcon from "@brands/codebuddy.svg";
import zcodeIcon from "@brands/zcode.png";
import grokIcon from "@brands/grok.png";
import droidIcon from "@brands/droid.png";
import piIcon from "@brands/pi.svg";
import opencodeIcon from "@brands/opencode.png";
import qqIcon from "@brands/qq.png";
import wechatIcon from "@brands/wechat.png";
import telegramIcon from "@brands/telegram.svg";
import discordIcon from "@brands/discord.svg";
import feishuIcon from "@brands/feishu.svg";
import gmailIcon from "@brands/mail-gmail.png";
import wechatQr from "@docs-assets/readme/wechat-group.png";
import qqQr from "@docs-assets/readme/qq-group.png";

export type Lang = "zh" | "en";

export type JellyMood =
  | "idle"
  | "running"
  | "waiting"
  | "completed"
  | "failed"
  | "compacting"
  | "stale";

export type JellyStyle = "vector" | "flat" | "sticker" | "mono" | "neon" | "chunky" | "fine";

export const JELLY_STYLE_LIST: Array<{
  id: JellyStyle;
  labelZh: string;
  labelEn: string;
  grid: string;
}> = [
  { id: "vector", labelZh: "矢量", labelEn: "Vector", grid: "SVG" },
  { id: "flat", labelZh: "扁平", labelEn: "Flat", grid: "17×12" },
  { id: "sticker", labelZh: "描边", labelEn: "Sticker", grid: "17×12" },
  { id: "mono", labelZh: "单色", labelEn: "Mono", grid: "17×12" },
  { id: "neon", labelZh: "霓虹", labelEn: "Neon", grid: "17×12" },
  { id: "chunky", labelZh: "大颗粒", labelEn: "Chunky", grid: "11×8" },
  { id: "fine", labelZh: "精细", labelEn: "Fine", grid: "33×24" },
];

export const BRAND_ICONS = {
  claude: claudeIcon,
  codex: codexIcon,
  cursor: cursorIcon,
  antigravity: antigravityIcon,
  qq: qqIcon,
  wechat: wechatIcon,
  telegram: telegramIcon,
  discord: discordIcon,
  feishu: feishuIcon,
  gmail: gmailIcon,
};

export const COMMUNITY_QRS = {
  wechat: wechatQr,
  qq: qqQr,
};

export interface PromoFilm {
  id: string;
  titleZh: string;
  titleEn: string;
  duration: string;
  descZh: string;
  descEn: string;
  srcZh: string;
  srcEn: string;
}

export const PROMO_FILMS: PromoFilm[] = [
  {
    id: "one-island",
    titleZh: "《一座岛》全功能速览",
    titleEn: "One Island — Full Feature Tour",
    duration: "0:43",
    descZh: "真实前端直出渲染：桌面上散落的窗口收进顶边小岛，一圈看尽待办、音乐歌词、消息、剪贴板、翻译与 AI 审批。",
    descEn: "Rendered straight from Fuyu's real UI: todos, lyrics, messages, clipboard, translate, and live AI approvals.",
    srcZh: "https://github.com/TixXin/fuyu/releases/download/media-assets/promo-001-one-island.mp4",
    srcEn: "https://github.com/TixXin/fuyu/releases/download/media-assets/promo-001-one-island-en.mp4",
  },
  {
    id: "one-day",
    titleZh: "《浮屿的一天》带旁白",
    titleEn: "A Day With Fuyu (Narrated)",
    duration: "0:41",
    descZh: "从清晨待办、午间切歌与会议倒计时到深夜编码，体验零打断的一整天桌面节奏。",
    descEn: "From morning focus and meetings to late-night coding — zero context switches all day.",
    srcZh: "https://github.com/TixXin/fuyu/releases/download/media-assets/promo-004-one-day.mp4",
    srcEn: "https://github.com/TixXin/fuyu/releases/download/media-assets/promo-004-one-day-en.mp4",
  },
  {
    id: "at-work",
    titleZh: "《用浮屿开发浮屿》实录",
    titleEn: "Building Fuyu With Fuyu",
    duration: "2:00",
    descZh: "多会话 AI Agent 并发开发、SSH 远程监控与手机离席审批的真实工作流演示。",
    descEn: "Multi-agent parallel development, SSH remote monitoring, and mobile approvals in action.",
    srcZh: "https://github.com/TixXin/fuyu/releases/download/media-assets/promo-005-at-work.mp4",
    srcEn: "https://github.com/TixXin/fuyu/releases/download/media-assets/promo-005-at-work-en.mp4",
  },
];

export interface AgentHarness {
  id: string;
  name: string;
  category: "cli" | "ide" | "cloud";
  accent: string;
  protocol: string;
  status: string;
  icon: string;
}

export interface OfficialPlugin {
  id: string;
  nameZh: string;
  nameEn: string;
  category: "productivity" | "dev" | "system" | "media";
  descZh: string;
  descEn: string;
  slot: string;
  previewZh: string;
  previewEn: string;
}

export interface DemoTrack {
  id: string;
  titleZh: string;
  titleEn: string;
  artistZh: string;
  artistEn: string;
  durationSec: number;
  accent: string;
  lyricsZh: string[];
  lyricsEn: string[];
}

export interface DemoClipboardItem {
  id: string;
  kind: "code" | "link" | "text" | "image";
  sourceZh: string;
  sourceEn: string;
  timeZh: string;
  timeEn: string;
  content: string;
  starred?: boolean;
}

export interface DemoMessage {
  id: string;
  app: "QQ" | "WeChat" | "Telegram" | "Discord" | "Feishu" | "Gmail";
  appZh: string;
  icon: string;
  color: string;
  senderZh: string;
  senderEn: string;
  textZh: string;
  textEn: string;
  time: string;
  unread: boolean;
}

export const RELEASE_URLS = {
  windows: "https://github.com/TixXin/fuyu/releases/latest",
  macos: "https://github.com/TixXin/fuyu/releases",
  github: "https://github.com/TixXin/fuyu",
  plugins: "https://github.com/TixXin/fuyu-plugins",
  cordis: "https://github.com/TixXin/tauri-cordis",
  discord: "https://discord.gg/azu5aZFuRY",
  qq: "https://qm.qq.com/q/EDhCUUcPse",
  issues: "https://github.com/TixXin/fuyu/issues",
};

export const JELLY_MOOD_META: Record<
  JellyMood,
  { color: string; labelZh: string; labelEn: string; code: string; descZh: string; descEn: string; event: string }
> = {
  idle: {
    color: "#F6E3D3",
    labelZh: "空闲待命",
    labelEn: "Idle",
    code: "IDLE // 00",
    descZh: "安静栖息在屏幕顶边，低功耗微光呼吸",
    descEn: "Resting quietly on the top edge with near-zero footprint",
    event: '{"phase":"idle","cpu":"0.1%","mem_mb":16.2}',
  },
  running: {
    color: "#6DB6F4",
    labelZh: "代理运行",
    labelEn: "Running",
    code: "EXEC // ACTIVE",
    descZh: "AI Agent 正在执行工具链与代码修改，触手律动巡航",
    descEn: "AI agent executing commands and edits with live tentacle pulse",
    event: '{"phase":"running","agent":"claude-code","tool":"Edit"}',
  },
  waiting: {
    color: "#FFCD3C",
    labelZh: "等你审批",
    labelEn: "Waiting",
    code: "WAIT // INPUT",
    descZh: "需要你的命令放行或回复确认，琥珀色脉冲提示",
    descEn: "Awaiting approval or user decision with amber alert signal",
    event: '{"phase":"waiting","hook":"PreToolUse","allow_remote":true}',
  },
  compacting: {
    color: "#6DB6F4",
    labelZh: "压缩上下文",
    labelEn: "Compacting",
    code: "COMPACT // MEM",
    descZh: "长对话上下文正在自动整理压缩，水母伸缩蓄力",
    descEn: "Context window compacting with rhythmic stretch animation",
    event: '{"phase":"compacting","tokens":"148k -> 32k"}',
  },
  completed: {
    color: "#5ED69E",
    labelZh: "任务完成",
    labelEn: "Completed",
    code: "SYNC // DONE",
    descZh: "所有步骤顺利收官，碧绿星光闪耀回报",
    descEn: "Task completed cleanly with bioluminescent green glow",
    event: '{"phase":"completed","exit":0,"elapsed_ms":4210}',
  },
  failed: {
    color: "#F2554C",
    labelZh: "运行报错",
    labelEn: "Failed",
    code: "ERR // HALT",
    descZh: "捕获异常中断，点击直达对应终端或编辑器定位",
    descEn: "Failure detected — one click jumps straight to the terminal",
    event: '{"phase":"failed","exit":1,"jump_focus":true}',
  },
  stale: {
    color: "#A9ADB8",
    labelZh: "可能中断",
    labelEn: "Stale",
    code: "LINK // STALE",
    descZh: "长时间未收到心跳回报，提示检查远程或卡住的会话",
    descEn: "No heartbeat received for 10m — inspect stalled session",
    event: '{"phase":"stale","last_seen_min":11,"ssh":"gpu-02"}',
  },
};

export const AGENT_HARNESSES: AgentHarness[] = [
  { id: "claude-code", name: "Claude Code", category: "cli", accent: "#E89B6C", protocol: "Hooks + Approval", status: "ONLINE", icon: claudeIcon },
  { id: "codex", name: "Codex CLI", category: "cli", accent: "#5ED69E", protocol: "TOML Hooks", status: "ONLINE", icon: codexIcon },
  { id: "cursor", name: "Cursor", category: "ide", accent: "#00C2FF", protocol: "IDE Bridge", status: "ONLINE", icon: cursorIcon },
  { id: "antigravity", name: "Antigravity", category: "ide", accent: "#7A3DFF", protocol: "Native Hooks", status: "ONLINE", icon: antigravityIcon },
  { id: "workbuddy", name: "WorkBuddy", category: "ide", accent: "#00FFC8", protocol: "Session Hook", status: "ONLINE", icon: workbuddyIcon },
  { id: "trae", name: "TRAE", category: "ide", accent: "#38BDF8", protocol: "IDE Hook", status: "ONLINE", icon: traeIcon },
  { id: "trae-cn", name: "TRAE CN", category: "ide", accent: "#60A5FA", protocol: "IDE Hook", status: "ONLINE", icon: traeIcon },
  { id: "qwen", name: "Qwen Code", category: "cli", accent: "#818CF8", protocol: "Lifecycle Hook", status: "ONLINE", icon: qwenIcon },
  { id: "kimi", name: "Kimi Code", category: "cli", accent: "#34D399", protocol: "Lifecycle Hook", status: "ONLINE", icon: kimiIcon },
  { id: "copilot", name: "Copilot CLI", category: "cli", accent: "#A78BFA", protocol: "CLI Hook", status: "ONLINE", icon: copilotIcon },
  { id: "dsh", name: "DeepSeek DSH", category: "cli", accent: "#4F8BFF", protocol: "Plugin + Approval", status: "ONLINE", icon: dshIcon },
  { id: "qoder", name: "Qoder", category: "ide", accent: "#2DD4BF", protocol: "IDE Hook", status: "ONLINE", icon: qoderIcon },
  { id: "codebuddy", name: "CodeBuddy Code", category: "cli", accent: "#F59E0B", protocol: "CLI Hook", status: "ONLINE", icon: codebuddyIcon },
  { id: "zcode", name: "ZCode", category: "ide", accent: "#FB7185", protocol: "Session Hook", status: "ONLINE", icon: zcodeIcon },
  { id: "grok", name: "Grok CLI", category: "cli", accent: "#E2E8F0", protocol: "CLI Hook", status: "ONLINE", icon: grokIcon },
  { id: "droid", name: "Droid", category: "cli", accent: "#22D3EE", protocol: "CLI Hook", status: "ONLINE", icon: droidIcon },
  { id: "pi", name: "pi", category: "cloud", accent: "#C084FC", protocol: "Plugin Bridge", status: "ONLINE", icon: piIcon },
  { id: "opencode", name: "OpenCode / API", category: "cloud", accent: "#00FFC8", protocol: "Open Hook + REST", status: "OPEN", icon: opencodeIcon },
];

export const OFFICIAL_PLUGINS: OfficialPlugin[] = [
  { id: "weather", nameZh: "实时天气", nameEn: "Weather", category: "system", descZh: "岛上极简气象胶囊与逐小时降水趋势", descEn: "Live atmospheric capsule with hourly forecast", slot: "island.pill", previewZh: "上海 · 19°C 晴 · 空气优 32", previewEn: "Tokyo · 19°C Clear · AQI 32" },
  { id: "stock", nameZh: "行情盯盘", nameEn: "Stock Ticker", category: "productivity", descZh: "A 股 / 美股 / 加密货币自选实时涨跌", descEn: "Real-time equity and crypto pulse in the bar", slot: "island.tab", previewZh: "NVDA +3.42% · BTC $98,420", previewEn: "NVDA +3.42% · BTC $98,420" },
  { id: "system-monitor", nameZh: "系统遥测", nameEn: "System Monitor", category: "system", descZh: "CPU、内存、网速毫秒级微曲线监控", descEn: "Real-time CPU, RAM and network sparklines", slot: "island.pill", previewZh: "CPU 8% · RAM 14.2G · ↓ 12.4 MB/s", previewEn: "CPU 8% · RAM 14.2G · ↓ 12.4 MB/s" },
  { id: "pomodoro", nameZh: "番茄专注", nameEn: "Pomodoro", category: "productivity", descZh: "沉浸式专注周期、休息护眼与统计环", descEn: "Deep focus intervals with break guidance", slot: "island.tab", previewZh: "专注中 24:18 · 今日第 3 轮", previewEn: "Focus 24:18 · Cycle 3 today" },
  { id: "file-search", nameZh: "极速文件检索", nameEn: "File Search", category: "system", descZh: "快捷键直达本地文档、代码与目录", descEn: "Instant local file & directory lookup", slot: "island.panel", previewZh: "命中 12 项 · island.md (0.8ms)", previewEn: "12 hits · island.md (0.8ms)" },
  { id: "github-issues", nameZh: "GitHub Issues", nameEn: "GitHub Issues", category: "dev", descZh: "订阅仓库工单动态，不切浏览器追踪进度", descEn: "Track repo issues & PR updates on-island", slot: "island.tab", previewZh: "#1284 v3 插件核稳定化 · 2 新评论", previewEn: "#1284 v3 plugin kernel · 2 comments" },
  { id: "world-clock", nameZh: "世界时钟", nameEn: "World Clock", category: "productivity", descZh: "跨时区协作团队一眼对齐当地时间", descEn: "Multi-timezone orbital clock for global teams", slot: "island.widget", previewZh: "北京 21:42 · 旧金山 05:42 · 东京 22:42", previewEn: "BJ 21:42 · SF 05:42 · TY 22:42" },
  { id: "calculator", nameZh: "快捷演算", nameEn: "Calculator", category: "productivity", descZh: "支持表达式、进制与单位换算的随手算", descEn: "Expression, unit and radix calculator", slot: "island.panel", previewZh: "0xFF * 16 = 4,080 (Enter 复制)", previewEn: "0xFF * 16 = 4,080 (Enter to copy)" },
  { id: "launcher", nameZh: "指令启动器", nameEn: "Launcher", category: "system", descZh: "秒启本地应用、命令与自定义工作流", descEn: "Launch apps and custom command workflows", slot: "island.panel", previewZh: "> cursor /Users/fuyu · 12ms 启动", previewEn: "> cursor /Users/fuyu · 12ms launch" },
  { id: "ecdict", nameZh: "离线英汉词典", nameEn: "Offline ECDICT", category: "productivity", descZh: "百万词库纯本地秒查，断网也能翻译", descEn: "Million-entry offline English-Chinese lexicon", slot: "island.panel", previewZh: "bioluminescent / adj. 生物发光的", previewEn: "bioluminescent / adj. emitting light" },
  { id: "image-host", nameZh: "图床直传", nameEn: "Image Host", category: "dev", descZh: "截图或拖图自动上传并复制 Markdown 链接", descEn: "Drop or capture images straight to CDN links", slot: "screenshot.action", previewZh: "已上传 R2 · ![](https://cdn/fuyu.webp)", previewEn: "Uploaded to R2 · Markdown copied" },
  { id: "now-playing", nameZh: "播放胶囊", nameEn: "Now Playing", category: "media", descZh: "自定义歌词与频谱样式的迷你媒体视图", descEn: "Custom lyrics & spectrum mini media display", slot: "island.pill", previewZh: "♪ 我把今天放在一座岛上 · 浮屿乐队", previewEn: "♪ One Island Above the Tide · Fuyu" },
  { id: "countdown", nameZh: "节点倒计时", nameEn: "Countdown", category: "productivity", descZh: "发版日、会议与纪念日精准倒数", descEn: "Launch dates and milestone countdowns", slot: "island.widget", previewZh: "v0.4.0 正式版发布 · 还有 14 天", previewEn: "v0.4.0 Stable Launch · 14 days left" },
  { id: "alarm", nameZh: "日程闹钟", nameEn: "Alarm", category: "productivity", descZh: "多组循环闹钟与柔和唤醒音", descEn: "Recurring alarms with ambient chimes", slot: "island.widget", previewZh: "下一次提醒 · 明日 09:30 站会", previewEn: "Next alarm · Tomorrow 09:30 Standup" },
  { id: "todo-digest", nameZh: "待办日报", nameEn: "Todo Digest", category: "productivity", descZh: "自动汇总今日已完成与延期任务复盘", descEn: "Automated daily completion recap", slot: "island.panel", previewZh: "今日完成 6/7 · 效率较昨日 +18%", previewEn: "6/7 done today · +18% vs yesterday" },
  { id: "todo-ring", nameZh: "完成度光环", nameEn: "Todo Ring", category: "productivity", descZh: "收起条上的进度光环，一眼看清今日推进", descEn: "Collapsed bar completion ring indicator", slot: "island.pill", previewZh: "今日推进环 75% · 还差 1 项核心待办", previewEn: "Daily ring 75% · 1 core task left" },
];

export const DEMO_TRACKS: DemoTrack[] = [
  {
    id: "one-island",
    titleZh: "一座岛",
    titleEn: "One Island",
    artistZh: "浮屿乐队 · 本地音乐",
    artistEn: "Fuyu Band · Local Audio",
    durationSec: 214,
    accent: "#5ED69E",
    lyricsZh: [
      "潮水退到屏幕的边上",
      "我把今天放在一座岛上",
      "零碎消息都在微光里靠岸",
      "用完它自己悄悄收起",
    ],
    lyricsEn: [
      "Tides recede along the screen edge",
      "I place today upon one quiet island",
      "Fleeting signals dock inside the glow",
      "Tucking back cleanly when you are done",
    ],
  },
  {
    id: "abyss-orbit",
    titleZh: "深海轨道",
    titleEn: "Bioluminescent Orbit",
    artistZh: "Fuyu Sound Lab · FLAC",
    artistEn: "Fuyu Sound Lab · FLAC",
    durationSec: 192,
    accent: "#00C2FF",
    lyricsZh: [
      "十七家代理在暗夜低声回报",
      "琥珀微光轻闪等待你批准",
      "十六兆内存托起整片星海",
      "无需切屏依然稳在心流中",
    ],
    lyricsEn: [
      "Seventeen agents hum across the dark",
      "Amber pulse awaits a single click",
      "Sixteen megabytes holding up the sky",
      "Stay inside the current of deep flow",
    ],
  },
];

export const DEMO_CLIPBOARD: DemoClipboardItem[] = [
  {
    id: "cb-1",
    kind: "code",
    sourceZh: "终端",
    sourceEn: "Terminal",
    timeZh: "1 分钟前",
    timeEn: "1m ago",
    content: "pnpm build:exe",
    starred: true,
  },
  {
    id: "cb-2",
    kind: "link",
    sourceZh: "链接 · 浏览器",
    sourceEn: "Link · Browser",
    timeZh: "3 分钟前",
    timeEn: "3m ago",
    content: "https://fuyu.ing",
  },
  {
    id: "cb-3",
    kind: "text",
    sourceZh: "聊天",
    sourceEn: "Chat",
    timeZh: "9 分钟前",
    timeEn: "9m ago",
    content: "下午三点的评审，会议室改到 302 了",
  },
  {
    id: "cb-4",
    kind: "image",
    sourceZh: "设计工具 · 图片 1280×720",
    sourceEn: "Design · Image 1280×720",
    timeZh: "16 分钟前",
    timeEn: "16m ago",
    content: "island-hero-mockup.png",
  },
];

export const DEMO_MESSAGES: DemoMessage[] = [
  {
    id: "m-1",
    app: "QQ",
    appZh: "QQ",
    icon: qqIcon,
    color: "#38BDF8",
    senderZh: "小林",
    senderEn: "Lin",
    textZh: "下午三点的评审，会议室改到 302 了",
    textEn: "3 PM design review moved to Room 302",
    time: "10:24",
    unread: true,
  },
  {
    id: "m-2",
    app: "WeChat",
    appZh: "微信",
    icon: wechatIcon,
    color: "#22C55E",
    senderZh: "星辰 · 产品",
    senderEn: "Chen · Product",
    textZh: "新版水母像素画风太丝滑了，今晚发 beta.3 吗？",
    textEn: "The new pixel jellyfish feels insanely crisp — shipping beta.3 tonight?",
    time: "10:21",
    unread: true,
  },
  {
    id: "m-3",
    app: "Telegram",
    appZh: "Telegram",
    icon: telegramIcon,
    color: "#38BDF8",
    senderZh: "Fuyu Remote Bot",
    senderEn: "Fuyu Remote Bot",
    textZh: "[SSH · gpu-node-02] Codex 已通过全部 42 项 Rust 单测",
    textEn: "[SSH · gpu-node-02] Codex passed all 42 Rust unit tests",
    time: "10:15",
    unread: false,
  },
  {
    id: "m-4",
    app: "Gmail",
    appZh: "邮件",
    icon: gmailIcon,
    color: "#F97316",
    senderZh: "GitHub · TixXin/fuyu",
    senderEn: "GitHub · TixXin/fuyu",
    textZh: "PR #1284 merged: Everything-is-a-Plugin v3 kernel stabilization",
    textEn: "PR #1284 merged: Everything-is-a-Plugin v3 kernel stabilization",
    time: "09:58",
    unread: false,
  },
];

export const TRANSLATION_PRESETS: Array<{
  src: string;
  zh: string;
  en: string;
}> = [
  {
    src: "One island on top of your screen, gathering every fleeting desktop workflow.",
    zh: "屏幕顶部的一座浮屿，收束桌面上所有转瞬即逝的效率工作流。",
    en: "One island on top of your screen, gathering every fleeting desktop workflow.",
  },
  {
    src: "不要为了看一眼 AI 审批、歌词或微信消息，反复打断当前的深度专注。",
    zh: "不要为了看一眼 AI 审批、歌词或微信消息，反复打断当前的深度专注。",
    en: "Never break deep flow again just to approve an AI agent, glance at lyrics, or check a message.",
  },
];
