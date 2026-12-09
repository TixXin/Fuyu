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

export const WALL_ROWS: Array<{ speedSec: number; reverse?: boolean; items: WallCardItem[] }> = [
  {
    speedSec: 88,
    items: [
      { kind: "idea", icon: "fx", hue: 22, titleZh: "汇率", titleEn: "FX Rates" },
      { kind: "real", icon: "music", hue: 328, titleZh: "换歌提示", titleEn: "Now Playing", readingZh: "一座岛 · 浮屿", readingEn: "One Island", widget: "bars" },
      { kind: "idea", icon: "water", hue: 165, titleZh: "喝水提醒", titleEn: "Hydration" },
      { kind: "real", icon: "digest", hue: 202, titleZh: "待办摘要", titleEn: "Todo Digest", readingZh: "3 项待办", readingEn: "3 todos", widget: "checks" },
      { kind: "idea", icon: "home", hue: 298, titleZh: "智能家居", titleEn: "Smart Home" },
      { kind: "real", icon: "alarm", hue: 148, titleZh: "闹钟", titleEn: "Alarm", readingZh: "07:30", readingEn: "07:30", widget: "dot" },
      { kind: "idea", icon: "parcel", hue: 40, titleZh: "快递进度", titleEn: "Parcels" },
      { kind: "real", icon: "launcher", hue: 188, titleZh: "应用启动台", titleEn: "Launcher", readingZh: "12 个应用", readingEn: "12 apps", widget: "text" },
    ],
  },
  {
    speedSec: 96,
    reverse: true,
    items: [
      { kind: "real", icon: "github", hue: 268, titleZh: "GitHub Issues", titleEn: "GitHub Issues", readingZh: "3 个未关闭", readingEn: "3 open", widget: "lines" },
      { kind: "idea", icon: "ci", hue: 215, titleZh: "CI 构建", titleEn: "CI Builds" },
      { kind: "real", icon: "weather", hue: 205, titleZh: "天气", titleEn: "Weather", readingZh: "18° 多云", readingEn: "18° Cloudy", widget: "text" },
      { kind: "idea", icon: "schedule", hue: 174, titleZh: "课程表", titleEn: "Timetable" },
      { kind: "real", icon: "countdown", hue: 344, titleZh: "倒数日", titleEn: "Countdown", readingZh: "还有 14 天", readingEn: "14 days", widget: "text" },
      { kind: "idea", icon: "rss", hue: 158, titleZh: "RSS 订阅", titleEn: "RSS Feed" },
      { kind: "real", icon: "pomodoro", hue: 14, titleZh: "番茄钟", titleEn: "Pomodoro", readingZh: "24:13", readingEn: "24:13", widget: "ring", progress: 72 },
      { kind: "idea", icon: "book", hue: 332, titleZh: "读书进度", titleEn: "Reading" },
    ],
  },
  {
    speedSec: 82,
    items: [
      { kind: "idea", icon: "anime", hue: 286, titleZh: "番剧更新", titleEn: "Anime Feed" },
      { kind: "real", icon: "clock", hue: 242, titleZh: "世界时钟", titleEn: "World Clock", readingZh: "东京 22:04", readingEn: "Tokyo 22:04", widget: "text" },
      { kind: "real", icon: "battery", hue: 142, titleZh: "电量", titleEn: "Battery", readingZh: "耳机 92%", readingEn: "Buds 92%", widget: "dot" },
      { kind: "idea", icon: "stock", hue: 102, titleZh: "基金估值", titleEn: "Funds" },
      { kind: "real", icon: "monitor", hue: 194, titleZh: "系统监控", titleEn: "Sys Monitor", readingZh: "CPU 12%", readingEn: "CPU 12%", widget: "spark" },
      { kind: "real", icon: "mcp", hue: 170, titleZh: "MCP 常驻", titleEn: "MCP Keeper", readingZh: "4 个服务", readingEn: "4 servers", widget: "dot" },
      { kind: "real", icon: "ring", hue: 38, titleZh: "待办进度环", titleEn: "Todo Ring", readingZh: "75%", readingEn: "75%", widget: "ring", progress: 75 },
      { kind: "idea", icon: "fx", hue: 22, titleZh: "油价提醒", titleEn: "Fuel Alert" },
    ],
  },
  {
    speedSec: 94,
    reverse: true,
    items: [
      { kind: "real", icon: "usb", hue: 196, titleZh: "外部存储", titleEn: "USB Drives", readingZh: "安全弹出", readingEn: "Safe Eject", widget: "dot" },
      { kind: "idea", icon: "home", hue: 298, titleZh: "米家设备", titleEn: "IoT Devices" },
      { kind: "real", icon: "heart", hue: 348, titleZh: "健康提醒", titleEn: "Health", readingZh: "护眼 18m", readingEn: "Rest 18m", widget: "ring", progress: 64 },
      { kind: "real", icon: "slurm", hue: 256, titleZh: "作业队列", titleEn: "Slurm Queue", readingZh: "2 运行中", readingEn: "2 running", widget: "lines" },
      { kind: "idea", icon: "parcel", hue: 40, titleZh: "快递", titleEn: "Shipping" },
      { kind: "real", icon: "weather", hue: 205, titleZh: "天气", titleEn: "Weather", readingZh: "18° 多云", readingEn: "18° Cloudy", widget: "text" },
      { kind: "idea", icon: "ci", hue: 215, titleZh: "部署流水线", titleEn: "Deploy CI" },
      { kind: "real", icon: "music", hue: 328, titleZh: "换歌提示", titleEn: "Track Toast", readingZh: "深海轨道", readingEn: "Abyss Orbit", widget: "bars" },
    ],
  },
  {
    speedSec: 90,
    items: [
      { kind: "real", icon: "pomodoro", hue: 14, titleZh: "番茄钟", titleEn: "Pomodoro", readingZh: "24:13", readingEn: "24:13", widget: "ring", progress: 72 },
      { kind: "idea", icon: "rss", hue: 158, titleZh: "RSS 订阅", titleEn: "RSS Feed" },
      { kind: "real", icon: "digest", hue: 202, titleZh: "待办摘要", titleEn: "Todo Digest", readingZh: "3 项待办", readingEn: "3 todos", widget: "checks" },
      { kind: "idea", icon: "book", hue: 332, titleZh: "读书进度", titleEn: "Reading" },
      { kind: "real", icon: "alarm", hue: 148, titleZh: "闹钟", titleEn: "Alarm", readingZh: "07:30", readingEn: "07:30", widget: "dot" },
      { kind: "idea", icon: "water", hue: 165, titleZh: "咖啡记录", titleEn: "Caffeine" },
      { kind: "real", icon: "monitor", hue: 194, titleZh: "系统监控", titleEn: "Sys Monitor", readingZh: "CPU 12%", readingEn: "CPU 12%", widget: "spark" },
      { kind: "idea", icon: "schedule", hue: 174, titleZh: "课程表", titleEn: "Classes" },
    ],
  },
  {
    speedSec: 100,
    reverse: true,
    items: [
      { kind: "real", icon: "launcher", hue: 188, titleZh: "应用启动台", titleEn: "Launcher", readingZh: "12 个应用", readingEn: "12 apps", widget: "text" },
      { kind: "idea", icon: "anime", hue: 286, titleZh: "番剧更新", titleEn: "Anime Feed" },
      { kind: "real", icon: "ring", hue: 38, titleZh: "待办进度环", titleEn: "Todo Ring", readingZh: "60%", readingEn: "60%", widget: "ring", progress: 60 },
      { kind: "idea", icon: "stock", hue: 102, titleZh: "加密货币", titleEn: "Crypto" },
      { kind: "real", icon: "clock", hue: 242, titleZh: "世界时钟", titleEn: "World Clock", readingZh: "东京 22:04", readingEn: "Tokyo 22:04", widget: "text" },
      { kind: "real", icon: "github", hue: 268, titleZh: "GitHub Issues", titleEn: "GitHub Issues", readingZh: "3 个未关闭", readingEn: "3 open", widget: "lines" },
      { kind: "idea", icon: "fx", hue: 22, titleZh: "汇率", titleEn: "FX Rates" },
      { kind: "real", icon: "countdown", hue: 344, titleZh: "倒数日", titleEn: "Countdown", readingZh: "还有 14 天", readingEn: "14 days", widget: "text" },
    ],
  },
];
