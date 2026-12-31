import qqIcon from "@brands/qq.png";
import wechatIcon from "@brands/wechat.png";
import telegramIcon from "@brands/telegram.svg";
import gmailIcon from "@brands/mail-gmail.png";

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
    content: "https://fuyu.tix.xin",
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
