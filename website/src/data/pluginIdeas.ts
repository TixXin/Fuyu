export interface PluginIdeaTile {
  kind: "ready" | "idea";
  titleZh: string;
  titleEn: string;
  subZh: string;
  subEn: string;
}

export const PLUGIN_IDEA_ROW_A: PluginIdeaTile[] = [
  { kind: "ready", titleZh: "天气", titleEn: "Weather", subZh: "18° 多云", subEn: "18° Cloudy" },
  { kind: "idea", titleZh: "实时汇率", titleEn: "FX Rates", subZh: "等你来写", subEn: "Build yours" },
  { kind: "ready", titleZh: "系统监控", titleEn: "Sys Monitor", subZh: "CPU 12%", subEn: "CPU 12%" },
  { kind: "idea", titleZh: "快递进度", titleEn: "Parcel Track", subZh: "等你来写", subEn: "Build yours" },
  { kind: "ready", titleZh: "番茄钟", titleEn: "Pomodoro", subZh: "24:13", subEn: "24:13" },
  { kind: "idea", titleZh: "智能家居", titleEn: "Smart Home", subZh: "等你来写", subEn: "Build yours" },
  { kind: "ready", titleZh: "MCP 常驻", titleEn: "MCP Keeper", subZh: "社区 · 4 运行", subEn: "Community · 4 up" },
  { kind: "idea", titleZh: "CI 构建状态", titleEn: "CI Builds", subZh: "等你来写", subEn: "Build yours" },
];

export const PLUGIN_IDEA_ROW_B: PluginIdeaTile[] = [
  { kind: "idea", titleZh: "番剧更新", titleEn: "Anime Feed", subZh: "等你来写", subEn: "Build yours" },
  { kind: "ready", titleZh: "外部存储", titleEn: "USB Drives", subZh: "安全弹出", subEn: "Safe Eject" },
  { kind: "idea", titleZh: "RSS 订阅", titleEn: "RSS Reader", subZh: "等你来写", subEn: "Build yours" },
  { kind: "ready", titleZh: "世界时钟", titleEn: "World Clock", subZh: "东京 22:04", subEn: "Tokyo 22:04" },
  { kind: "idea", titleZh: "课程表", titleEn: "Timetable", subZh: "等你来写", subEn: "Build yours" },
  { kind: "ready", titleZh: "作业队列", titleEn: "Slurm Queue", subZh: "社区 · 2 运行", subEn: "Community · 2 up" },
  { kind: "idea", titleZh: "读书进度", titleEn: "Reading Log", subZh: "等你来写", subEn: "Build yours" },
  { kind: "ready", titleZh: "提词器", titleEn: "Teleprompter", subZh: "1.0× 滚动", subEn: "1.0× Scroll" },
];
