export type Lang = "zh" | "en";

export type JellyMood =
  | "idle"
  | "running"
  | "waiting"
  | "completed"
  | "failed"
  | "compacting"
  | "stale";

export type JellyStyle = "vector" | "pixel";

export interface AgentHarness {
  id: string;
  name: string;
  category: "cli" | "ide" | "cloud";
  accent: string;
  protocol: string;
  status: string;
}

export interface OfficialPlugin {
  id: string;
  nameZh: string;
  nameEn: string;
  category: "productivity" | "dev" | "system" | "media";
  descZh: string;
  descEn: string;
  slot: string;
}

export interface DemoTrack {
  id: string;
  title: string;
  artist: string;
  album: string;
  durationSec: number;
  accent: string;
  lyrics: string[];
}

export interface DemoClipboardItem {
  id: string;
  kind: "code" | "link" | "text" | "color";
  source: string;
  time: string;
  content: string;
  preview?: string;
}

export interface DemoMessage {
  id: string;
  app: "WeChat" | "QQ" | "Telegram" | "Discord" | "Feishu" | "Gmail";
  appZh: string;
  color: string;
  sender: string;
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
  { color: string; labelZh: string; labelEn: string; code: string; descZh: string; descEn: string }
> = {
  idle: {
    color: "#F6E3D3",
    labelZh: "空闲待命",
    labelEn: "Idle",
    code: "IDLE // 00",
    descZh: "安静栖息在屏幕顶边，低功耗微光呼吸",
    descEn: "Resting quietly on the top edge with near-zero footprint",
  },
  running: {
    color: "#6DB6F4",
    labelZh: "代理运行",
    labelEn: "Running",
    code: "EXEC // ACTIVE",
    descZh: "AI Agent 正在执行工具链与代码修改，触手律动巡航",
    descEn: "AI agent executing commands and edits with live tentacle pulse",
  },
  waiting: {
    color: "#FFCD3C",
    labelZh: "等你审批",
    labelEn: "Waiting",
    code: "WAIT // INPUT",
    descZh: "需要你的命令放行或回复确认，琥珀色脉冲提示",
    descEn: "Awaiting approval or user decision with amber alert signal",
  },
  compacting: {
    color: "#6DB6F4",
    labelZh: "压缩上下文",
    labelEn: "Compacting",
    code: "COMPACT // MEM",
    descZh: "长对话上下文正在自动整理压缩，水母伸缩蓄力",
    descEn: "Context window compacting with rhythmic stretch animation",
  },
  completed: {
    color: "#5ED69E",
    labelZh: "任务完成",
    labelEn: "Completed",
    code: "SYNC // DONE",
    descZh: "所有步骤顺利收官，碧绿星光闪耀回报",
    descEn: "Task completed cleanly with bioluminescent green glow",
  },
  failed: {
    color: "#F2554C",
    labelZh: "运行报错",
    labelEn: "Failed",
    code: "ERR // HALT",
    descZh: "捕获异常中断，点击直达对应终端或编辑器定位",
    descEn: "Failure detected — one click jumps straight to the terminal",
  },
  stale: {
    color: "#A9ADB8",
    labelZh: "可能中断",
    labelEn: "Stale",
    code: "LINK // STALE",
    descZh: "长时间未收到心跳回报，提示检查远程或卡住的会话",
    descEn: "No heartbeat received for 10m — inspect stalled session",
  },
};

export const AGENT_HARNESSES: AgentHarness[] = [
  { id: "claude-code", name: "Claude Code", category: "cli", accent: "#E89B6C", protocol: "Hooks + Approval", status: "ONLINE" },
  { id: "codex", name: "Codex CLI", category: "cli", accent: "#5ED69E", protocol: "TOML Hooks", status: "ONLINE" },
  { id: "cursor", name: "Cursor", category: "ide", accent: "#00C2FF", protocol: "IDE Bridge", status: "ONLINE" },
  { id: "antigravity", name: "Antigravity", category: "ide", accent: "#7A3DFF", protocol: "Native Hooks", status: "ONLINE" },
  { id: "workbuddy", name: "WorkBuddy", category: "ide", accent: "#00FFC8", protocol: "Session Hook", status: "ONLINE" },
  { id: "trae", name: "TRAE", category: "ide", accent: "#38BDF8", protocol: "IDE Hook", status: "ONLINE" },
  { id: "trae-cn", name: "TRAE CN", category: "ide", accent: "#60A5FA", protocol: "IDE Hook", status: "ONLINE" },
  { id: "qwen", name: "Qwen Code", category: "cli", accent: "#818CF8", protocol: "Lifecycle Hook", status: "ONLINE" },
  { id: "kimi", name: "Kimi Code", category: "cli", accent: "#34D399", protocol: "Lifecycle Hook", status: "ONLINE" },
  { id: "copilot", name: "Copilot CLI", category: "cli", accent: "#A78BFA", protocol: "CLI Hook", status: "ONLINE" },
  { id: "dsh", name: "DeepSeek Harness", category: "cli", accent: "#4F8BFF", protocol: "Plugin + Approval", status: "ONLINE" },
  { id: "qoder", name: "Qoder", category: "ide", accent: "#2DD4BF", protocol: "IDE Hook", status: "ONLINE" },
  { id: "codebuddy", name: "CodeBuddy Code", category: "cli", accent: "#F59E0B", protocol: "CLI Hook", status: "ONLINE" },
  { id: "zcode", name: "ZCode", category: "ide", accent: "#FB7185", protocol: "Session Hook", status: "ONLINE" },
  { id: "grok", name: "Grok CLI", category: "cli", accent: "#E2E8F0", protocol: "CLI Hook", status: "ONLINE" },
  { id: "droid", name: "Droid", category: "cli", accent: "#22D3EE", protocol: "CLI Hook", status: "ONLINE" },
  { id: "pi", name: "pi / OpenCode", category: "cloud", accent: "#C084FC", protocol: "Plugin Bridge", status: "ONLINE" },
];

export const OFFICIAL_PLUGINS: OfficialPlugin[] = [
  { id: "weather", nameZh: "实时天气", nameEn: "Weather", category: "system", descZh: "岛上极简气象胶囊与逐小时降水趋势", descEn: "Live atmospheric capsule with hourly forecast", slot: "island.pill" },
  { id: "stock", nameZh: "行情盯盘", nameEn: "Stock Ticker", category: "productivity", descZh: "A 股 / 美股 / 加密货币自选实时涨跌", descEn: "Real-time equity and crypto pulse in the bar", slot: "island.tab" },
  { id: "system-monitor", nameZh: "系统遥测", nameEn: "System Monitor", category: "system", descZh: "CPU、内存、网速毫秒级微曲线监控", descEn: "Real-time CPU, RAM and network sparklines", slot: "island.pill" },
  { id: "pomodoro", nameZh: "番茄专注", nameEn: "Pomodoro", category: "productivity", descZh: "沉浸式专注周期、休息护眼与统计环", descEn: "Deep focus intervals with break guidance", slot: "island.tab" },
  { id: "file-search", nameZh: "极速文件检索", nameEn: "File Search", category: "system", descZh: "快捷键直达本地文档、代码与目录", descEn: "Instant local file & directory lookup", slot: "island.panel" },
  { id: "github-issues", nameZh: "GitHub Issues", nameEn: "GitHub Issues", category: "dev", descZh: "订阅仓库工单动态，不切浏览器追踪进度", descEn: "Track repo issues & PR updates on-island", slot: "island.tab" },
  { id: "world-clock", nameZh: "世界时钟", nameEn: "World Clock", category: "productivity", descZh: "跨时区协作团队一眼对齐当地时间", descEn: "Multi-timezone orbital clock for global teams", slot: "island.widget" },
  { id: "calculator", nameZh: "快捷演算", nameEn: "Calculator", category: "productivity", descZh: "支持表达式、进制与单位换算的随手算", descEn: "Expression, unit and radix calculator", slot: "island.panel" },
  { id: "launcher", nameZh: "指令启动器", nameEn: "Launcher", category: "system", descZh: "秒启本地应用、命令与自定义工作流", descEn: "Launch apps and custom command workflows", slot: "island.panel" },
  { id: "ecdict", nameZh: "离线英汉词典", nameEn: "Offline ECDICT", category: "productivity", descZh: "百万词库纯本地秒查，断网也能翻译", descEn: "Million-entry offline English-Chinese lexicon", slot: "island.panel" },
  { id: "image-host", nameZh: "图床直传", nameEn: "Image Host", category: "dev", descZh: "截图或拖图自动上传并复制 Markdown 链接", descEn: "Drop or capture images straight to CDN links", slot: "screenshot.action" },
  { id: "now-playing", nameZh: "播放胶囊", nameEn: "Now Playing", category: "media", descZh: "自定义歌词与频谱样式的迷你媒体视图", descEn: "Custom lyrics & spectrum mini media display", slot: "island.pill" },
  { id: "countdown", nameZh: "节点倒计时", nameEn: "Countdown", category: "productivity", descZh: "发版日、会议与纪念日精准倒数", descEn: "Launch dates and milestone countdowns", slot: "island.widget" },
  { id: "alarm", nameZh: "日程闹钟", nameEn: "Alarm", category: "productivity", descZh: "多组循环闹钟与柔和唤醒音", descEn: "Recurring alarms with ambient chimes", slot: "island.widget" },
  { id: "todo-digest", nameZh: "待办日报", nameEn: "Todo Digest", category: "productivity", descZh: "自动汇总今日已完成与延期任务复盘", descEn: "Automated daily completion recap", slot: "island.panel" },
  { id: "todo-ring", nameZh: "完成度光环", nameEn: "Todo Ring", category: "productivity", descZh: "收起条上的进度光环，一眼看清今日推进", descEn: "Collapsed bar completion ring indicator", slot: "island.pill" },
];

export const DEMO_TRACKS: DemoTrack[] = [
  {
    id: "abyss-drift",
    title: "Bioluminescent Orbit",
    artist: "Fuyu Sound Lab",
    album: "Deep Trench Telemetry",
    durationSec: 214,
    accent: "#00C2FF",
    lyrics: [
      "Floating quiet at the edge of light",
      "Every window folds into the night",
      "Signal humming in the sapphire tide",
      "One small island, worlds aligned inside",
    ],
  },
  {
    id: "zero-context",
    title: "Zero Context Switch",
    artist: "Tauri Collective",
    album: "16MB Horizons",
    durationSec: 186,
    accent: "#00FFC8",
    lyrics: [
      "Seventeen agents whisper through the glass",
      "Amber pulse — approve and let it pass",
      "Keystrokes gliding on a velvet beam",
      "Stay inside the current of your stream",
    ],
  },
  {
    id: "neon-jelly",
    title: "Phosphor Jellyfish",
    artist: "Cordis Ensemble",
    album: "Abyssal v3",
    durationSec: 242,
    accent: "#7A3DFF",
    lyrics: [
      "Four translucent currents drift below",
      "Drifting through the cobalt afterglow",
      "Plugins blooming from a single core",
      "Everything an island can explore",
    ],
  },
];

export const DEMO_CLIPBOARD: DemoClipboardItem[] = [
  {
    id: "cb-1",
    kind: "code",
    source: "Ghostty · zsh",
    time: "12s ago",
    content: "npm create fuyu-plugin@latest",
  },
  {
    id: "cb-2",
    kind: "link",
    source: "Arc Browser",
    time: "2m ago",
    content: "https://github.com/TixXin/tauri-cordis",
  },
  {
    id: "cb-3",
    kind: "color",
    source: "Figma",
    time: "8m ago",
    content: "#00C2FF · Abyssal Cyan Glow",
    preview: "#00C2FF",
  },
  {
    id: "cb-4",
    kind: "text",
    source: "Claude Code",
    time: "15m ago",
    content: "Release note: Add interactive orbital island sandbox for zero-install evaluation.",
  },
];

export const DEMO_MESSAGES: DemoMessage[] = [
  {
    id: "m-1",
    app: "WeChat",
    appZh: "微信",
    color: "#22C55E",
    sender: "林深 · Design",
    textZh: "新版水母像素画风太丝滑了，今晚发 beta.3 吗？",
    textEn: "The new pixel jellyfish feels insanely crisp — shipping beta.3 tonight?",
    time: "刚刚",
    unread: true,
  },
  {
    id: "m-2",
    app: "Telegram",
    appZh: "Telegram",
    color: "#38BDF8",
    sender: "Fuyu Remote Bot",
    textZh: "[SSH · gpu-node-02] Codex 已通过全部 42 项 Rust 单测",
    textEn: "[SSH · gpu-node-02] Codex passed all 42 Rust unit tests",
    time: "1m",
    unread: true,
  },
  {
    id: "m-3",
    app: "Gmail",
    appZh: "邮件",
    color: "#F97316",
    sender: "GitHub · TixXin/fuyu",
    textZh: "PR #1284 merged: Everything-is-a-Plugin v3 kernel stabilization",
    textEn: "PR #1284 merged: Everything-is-a-Plugin v3 kernel stabilization",
    time: "6m",
    unread: false,
  },
  {
    id: "m-4",
    app: "Discord",
    appZh: "Discord",
    color: "#818CF8",
    sender: "Kira · #plugins",
    textZh: "刚用 tauri-cordis 写了天气和行情两个 v3 插件，已提市场审核！",
    textEn: "Just shipped Weather + Stock v3 plugins with tauri-cordis!",
    time: "14m",
    unread: false,
  },
];

export const TRANSLATION_PRESETS: Array<{
  src: string;
  zh: string;
  en: string;
  ja: string;
  ko: string;
}> = [
  {
    src: "One island on top of your screen, gathering every fleeting desktop workflow.",
    zh: "屏幕顶部的一座浮屿，收束桌面上所有转瞬即逝的效率工作流。",
    en: "One island on top of your screen, gathering every fleeting desktop workflow.",
    ja: "画面上部に浮かぶひとつの島が、デスクトップのあらゆる作業を静かに束ねる。",
    ko: "화면 상단에 떠 있는 하나의 섬이 데스크톱의 모든 효율 워크플로우를 하나로 모읍니다.",
  },
  {
    src: "不要为了看一眼 AI 审批、歌词或微信消息，反复打断当前的深度专注。",
    zh: "不要为了看一眼 AI 审批、歌词或微信消息，反复打断当前的深度专注。",
    en: "Never break deep flow again just to approve an AI agent, glance at lyrics, or check a message.",
    ja: "AI承認や歌詞、メッセージを確認するたびに深い集中を途切れさせる必要はありません。",
    ko: "AI 승인이나 가사, 메시지를 확인하기 위해 깊은 몰입을 더 이상 끊지 마세요.",
  },
  {
    src: "pnpm heavy -- cargo test --manifest-path src-tauri/Cargo.toml",
    zh: "通过重任务队列执行 Rust 后端单元测试，与其它代理会话共享编译缓存。",
    en: "Runs Rust backend unit tests via the shared heavy-task lane without clobbering build cache.",
    ja: "共有タスクキュー経由で Rust バックエンドの単体テストを実行します。",
    ko: "공유 작업 큐를 통해 Rust 백엔드 단위 테스트를 안전하게 실행합니다.",
  },
];
