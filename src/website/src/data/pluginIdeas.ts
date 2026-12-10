export type WallIconKey =
  | "weather"
  | "pomodoro"
  | "monitor"
  | "alarm"
  | "clock"
  | "countdown"
  | "launcher"
  | "music"
  | "digest"
  | "ring"
  | "github"
  | "usb"
  | "heart"
  | "mcp"
  | "slurm"
  | "fx"
  | "water"
  | "home"
  | "parcel"
  | "rss"
  | "book"
  | "schedule"
  | "ci"
  | "anime"
  | "stock"
  | "battery";

export type WallWidgetKind = "ring" | "bars" | "spark" | "dot" | "checks" | "lines" | "text";

export interface WallCardItem {
  kind: "real" | "idea";
  icon: WallIconKey;
  hue: number;
  titleZh: string;
  titleEn: string;
  readingZh?: string;
  readingEn?: string;
  widget?: WallWidgetKind;
  progress?: number;
}

const BASE_ROWS: Array<{ speedSec: number; reverse?: boolean; items: WallCardItem[] }> = [
  {
    speedSec: 94,
    items: [
      { kind: "idea", icon: "fx", hue: 24, titleZh: "实时汇率", titleEn: "FX Rates" },
      { kind: "real", icon: "music", hue: 328, titleZh: "换歌提示", titleEn: "Now Playing", readingZh: "一座岛 · 浮屿", readingEn: "One Island", widget: "bars" },
      { kind: "idea", icon: "water", hue: 165, titleZh: "喝水打卡", titleEn: "Hydration" },
      { kind: "idea", icon: "ci", hue: 215, titleZh: "Vercel 部署", titleEn: "Vercel Deploys" },
      { kind: "real", icon: "digest", hue: 202, titleZh: "待办摘要", titleEn: "Todo Digest", readingZh: "3 项待办", readingEn: "3 todos", widget: "checks" },
      { kind: "idea", icon: "home", hue: 298, titleZh: "智能家居", titleEn: "Smart Home" },
      { kind: "idea", icon: "parcel", hue: 40, titleZh: "快递进度", titleEn: "Parcel Track" },
      { kind: "real", icon: "alarm", hue: 148, titleZh: "闹钟", titleEn: "Alarm", readingZh: "07:30", readingEn: "07:30", widget: "dot" },
      { kind: "idea", icon: "slurm", hue: 256, titleZh: "Docker 容器", titleEn: "Docker Status" },
      { kind: "idea", icon: "anime", hue: 286, titleZh: "番剧更新", titleEn: "Anime Feed" },
    ],
  },
  {
    speedSec: 102,
    reverse: true,
    items: [
      { kind: "idea", icon: "github", hue: 268, titleZh: "PR 评审队列", titleEn: "PR Review Queue" },
      { kind: "real", icon: "weather", hue: 205, titleZh: "天气", titleEn: "Weather", readingZh: "18° 多云", readingEn: "18° Cloudy", widget: "text" },
      { kind: "idea", icon: "schedule", hue: 174, titleZh: "课程表", titleEn: "Timetable" },
      { kind: "idea", icon: "rss", hue: 158, titleZh: "RSS 订阅", titleEn: "RSS Reader" },
      { kind: "real", icon: "pomodoro", hue: 14, titleZh: "番茄钟", titleEn: "Pomodoro", readingZh: "24:13", readingEn: "24:13", widget: "ring", progress: 72 },
      { kind: "idea", icon: "book", hue: 332, titleZh: "读书进度", titleEn: "Reading Log" },
      { kind: "idea", icon: "stock", hue: 108, titleZh: "基金估值", titleEn: "Fund Pulse" },
      { kind: "real", icon: "countdown", hue: 344, titleZh: "倒数日", titleEn: "Countdown", readingZh: "还有 14 天", readingEn: "14 days", widget: "text" },
      { kind: "idea", icon: "mcp", hue: 184, titleZh: "API 额度余额", titleEn: "API Credits" },
      { kind: "idea", icon: "clock", hue: 242, titleZh: "航班动态", titleEn: "Flight Gate" },
    ],
  },
  {
    speedSec: 88,
    items: [
      { kind: "idea", icon: "ci", hue: 210, titleZh: "GitHub Actions", titleEn: "GH Actions" },
      { kind: "idea", icon: "fx", hue: 32, titleZh: "油价提醒", titleEn: "Fuel Alert" },
      { kind: "real", icon: "monitor", hue: 194, titleZh: "系统监控", titleEn: "Sys Monitor", readingZh: "CPU 12%", readingEn: "CPU 12%", widget: "spark" },
      { kind: "idea", icon: "monitor", hue: 12, titleZh: "Sentry 告警", titleEn: "Sentry Alerts" },
      { kind: "real", icon: "mcp", hue: 170, titleZh: "MCP 常驻", titleEn: "MCP Keeper", readingZh: "4 个服务", readingEn: "4 servers", widget: "dot" },
      { kind: "idea", icon: "anime", hue: 312, titleZh: "Steam 史低", titleEn: "Steam Deals" },
      { kind: "idea", icon: "water", hue: 190, titleZh: "咖啡因记录", titleEn: "Caffeine Log" },
      { kind: "real", icon: "ring", hue: 38, titleZh: "待办进度环", titleEn: "Todo Ring", readingZh: "75%", readingEn: "75%", widget: "ring", progress: 75 },
      { kind: "idea", icon: "slurm", hue: 264, titleZh: "SSH 节点延迟", titleEn: "SSH Latency" },
      { kind: "idea", icon: "book", hue: 48, titleZh: "每日一句", titleEn: "Daily Quote" },
    ],
  },
  {
    speedSec: 98,
    reverse: true,
    items: [
      { kind: "idea", icon: "home", hue: 298, titleZh: "米家温湿度", titleEn: "Room Climate" },
      { kind: "real", icon: "usb", hue: 196, titleZh: "外部存储", titleEn: "USB Drives", readingZh: "T7 · 安全弹出", readingEn: "T7 · Safe Eject", widget: "dot" },
      { kind: "idea", icon: "parcel", hue: 36, titleZh: "外卖到达", titleEn: "Food Delivery" },
      { kind: "idea", icon: "stock", hue: 132, titleZh: "加密货币", titleEn: "Crypto Pulse" },
      { kind: "real", icon: "heart", hue: 348, titleZh: "健康提醒", titleEn: "Health", readingZh: "护眼 18m", readingEn: "Rest 18m", widget: "ring", progress: 64 },
      { kind: "idea", icon: "launcher", hue: 224, titleZh: "快捷键备忘", titleEn: "Cheat Sheet" },
      { kind: "idea", icon: "music", hue: 338, titleZh: "播客订阅", titleEn: "Podcast Feed" },
      { kind: "real", icon: "slurm", hue: 256, titleZh: "作业队列", titleEn: "Slurm Queue", readingZh: "2 运行中", readingEn: "2 running", widget: "lines" },
      { kind: "idea", icon: "github", hue: 152, titleZh: "NPM 下载量", titleEn: "NPM Stats" },
      { kind: "idea", icon: "schedule", hue: 186, titleZh: "地铁下一班", titleEn: "Next Train" },
    ],
  },
  {
    speedSec: 92,
    items: [
      { kind: "idea", icon: "mcp", hue: 276, titleZh: "Tailscale 节点", titleEn: "Tailscale Mesh" },
      { kind: "idea", icon: "book", hue: 320, titleZh: "每日背单词", titleEn: "Daily Vocab" },
      { kind: "real", icon: "clock", hue: 242, titleZh: "世界时钟", titleEn: "World Clock", readingZh: "东京 22:04", readingEn: "Tokyo 22:04", widget: "text" },
      { kind: "idea", icon: "heart", hue: 6, titleZh: "健身打卡", titleEn: "Workout Log" },
      { kind: "idea", icon: "ci", hue: 198, titleZh: "Webhook 监听", titleEn: "Webhook Feed" },
      { kind: "real", icon: "stock", hue: 112, titleZh: "自选股", titleEn: "Stocks", readingZh: "NVDA +3.4%", readingEn: "NVDA +3.4%", widget: "spark" },
      { kind: "idea", icon: "anime", hue: 292, titleZh: "游戏开服表", titleEn: "Game Drops" },
      { kind: "idea", icon: "rss", hue: 44, titleZh: "Hacker News", titleEn: "Hacker News" },
      { kind: "real", icon: "battery", hue: 142, titleZh: "电量", titleEn: "Battery", readingZh: "耳机 92%", readingEn: "Buds 92%", widget: "dot" },
      { kind: "idea", icon: "home", hue: 162, titleZh: "空气净化器", titleEn: "Air Purifier" },
    ],
  },
  {
    speedSec: 104,
    reverse: true,
    items: [
      { kind: "idea", icon: "digest", hue: 208, titleZh: "Linear 工单", titleEn: "Linear Tasks" },
      { kind: "real", icon: "github", hue: 268, titleZh: "GitHub Issues", titleEn: "GitHub Issues", readingZh: "3 个未关闭", readingEn: "3 open", widget: "lines" },
      { kind: "idea", icon: "fx", hue: 28, titleZh: "金价实时看", titleEn: "Gold Price" },
      { kind: "idea", icon: "launcher", hue: 176, titleZh: "代码片段库", titleEn: "Snippet Vault" },
      { kind: "real", icon: "launcher", hue: 188, titleZh: "应用启动台", titleEn: "Launcher", readingZh: "12 个应用", readingEn: "12 apps", widget: "text" },
      { kind: "idea", icon: "monitor", hue: 248, titleZh: "云账单预警", titleEn: "Cloud Spend" },
      { kind: "idea", icon: "weather", hue: 200, titleZh: "紫外线指数", titleEn: "UV Index" },
      { kind: "real", icon: "countdown", hue: 46, titleZh: "下班倒计时", titleEn: "Off-Work", readingZh: "01:42:18", readingEn: "01:42:18", widget: "ring", progress: 82 },
      { kind: "idea", icon: "parcel", hue: 16, titleZh: "Notion 速记", titleEn: "Notion Inbox" },
      { kind: "idea", icon: "ring", hue: 144, titleZh: "习惯连续天数", titleEn: "Habit Streak" },
    ],
  },
];

function rotateItems(items: WallCardItem[], offset: number): WallCardItem[] {
  const n = items.length;
  const k = ((offset % n) + n) % n;
  return [...items.slice(k), ...items.slice(0, k)];
}

export const WALL_ROWS: Array<{ speedSec: number; reverse?: boolean; items: WallCardItem[] }> = [
  ...BASE_ROWS,
  ...BASE_ROWS.map((row, idx) => ({
    speedSec: row.speedSec + (idx % 2 === 0 ? 7 : -5),
    reverse: !row.reverse,
    items: rotateItems(row.items, 3 + idx),
  })),
];
