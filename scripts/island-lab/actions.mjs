export const NOTCHES = [
  { label: "Air 13 寸（208×37.5）", width: 208, height: 37.5 },
  { label: "Pro 14 寸（185×32）", width: 185, height: 32 },
  { label: "Pro 16 寸（185×38）", width: 185, height: 38 },
];

export const PAGES = [
  ["todo", "待办"], ["agents", "Agent"], ["music", "音乐"], ["calendar", "日历"],
  ["qq", "消息"], ["clipboard", "剪贴板"], ["shelf", "文件中转"], ["screenshots", "截图"],
];

export function qqMessage(now, title = "张三", body = "下午三点的会改到四点了，记得带上周报") {
  const id = `lab-${now}`;
  return {
    event: "qq-notifications-changed",
    payload: {
      snapshot: { revision: now, enabled: true, status: "listening", items: [{ id, title, body, createdAt: now }], error: null },
      newestId: id,
      windowVisible: true,
    },
  };
}

export const MARKDOWN_MESSAGE = [
  "**WebDev 前 20 有变动**",
  "",
  "| 排名 | 模型 | 分数 | 变化 |",
  "|---:|---|---:|:---:|",
  ...Array.from({ length: 14 }, (_, index) => `| ${index + 1} | Model-${String.fromCharCode(65 + index)}-Reasoning-Preview | ${1500 - index * 7} | ${index % 4 === 1 ? "↑1" : "—"} |`),
  "",
  "完整榜单：[WebDev Arena](https://example.com/leaderboard/webdev)",
].join("\n");

export const SYMBOL_CHAT = "周五 *下午* 3 点开会，#2 会议室\n文件 report_final_v2.docx 在 https://example.com/a_b。谢谢";

export function wechatMessage(now, chat = "产品群", contact = "李四", preview = "新版设计稿放在共享盘了，大家看一下") {
  const message = { chat, contact, preview, unread: 3, at: now };
  return {
    event: "wechat-reminder-changed",
    payload: {
      snapshot: {
        revision: now, enabled: true, status: "listening", pending: true, lastAttentionAt: now, error: null,
        message, items: [{ at: now, message, reason: null }], exposeUi: false, exposeStatus: null, hideTaskbarButton: false,
      },
      windowVisible: true,
    },
  };
}

export function trackNotification(title = "安和桥", artist = "宋冬野") {
  return {
    event: "plugin-notification",
    payload: {
      pluginId: "@fuyu/now-playing", pluginName: null, title, body: artist,
      durationMs: 3000, actions: [], layout: "inline", controls: "media",
    },
  };
}

export function pluginNotification(layout = "inline") {
  return {
    event: "plugin-notification",
    payload: {
      pluginId: "dev.lab", pluginName: { "zh-CN": "实验台", en: "Lab" }, title: "构建完成",
      body: layout === "card" ? "main 分支的 CI 跑完了，34 个回归页全部通过。" : "CI 全部通过",
      durationMs: 6000, actions: layout === "card" ? [{ id: "open", title: "查看" }] : [], icon: "plugin", layout,
    },
  };
}

export const levelChange = (kind, level, muted = false) => ({
  event: "system-level-changed",
  payload: kind === "volume" ? { kind, level, muted } : { kind, level },
});

export const deviceAlert = (payload) => ({ event: "device-alert", payload });

export function agentStatus(phase, title = "给岛加上刘海形态") {
  return { phase, name: "实验台", title, agent: "claudeCode", host: "实验台", cwd: "/Users/you/projects/demo" };
}

export function permissionRequest(now, agent = "claude") {
  return {
    session_id: `lab-${now}`, cwd: "/Users/you/projects/demo", hook_event_name: "PermissionRequest",
    tool_name: "Bash", tool_input: { command: agent === "codex" ? "pnpm test" : "git push origin main", description: "实验台发起的审批" },
  };
}

export function questionRequest(now) {
  return {
    session_id: `lab-${now}`, cwd: "/Users/you/projects/demo", hook_event_name: "PreToolUse", tool_name: "AskUserQuestion",
    tool_input: {
      questions: [{
        question: "刘海形态默认打开吗？", header: "刘海", multiSelect: false,
        options: [{ label: "默认打开", description: "有刘海的屏自动贴合" }, { label: "默认关闭", description: "要用的人自己打开" }],
      }],
    },
  };
}

function coverArt(top, bottom, mark) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="160" height="160" viewBox="0 0 160 160"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="${top}"/><stop offset="100%" stop-color="${bottom}"/></linearGradient></defs><rect width="160" height="160" rx="24" fill="url(#g)"/><text x="80" y="96" text-anchor="middle" font-size="48" font-family="sans-serif" fill="#ffffff">${mark}</text></svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

const CHINESE_LRC = [
  "[00:01.00]让我再看你一遍",
  "[00:08.00]从南到北",
  "[00:14.00]像是被五环路蒙住的双眼",
  "[00:22.00]请你再讲一遍",
  "[00:29.00]关于那天",
  "[00:36.00]抱着盒子的姑娘和擦汗的男人",
  "[00:46.00]我知道 那些夏天就像青春一样回不来",
].join("\n");

const BILINGUAL_LRC = [
  "[00:01.00]<00:01.00>Yesterday <00:03.00>all <00:03.60>my <00:04.20>troubles <00:05.20>seemed <00:06.00>so <00:06.60>far <00:07.20>away<00:08.80>",
  "[00:09.50]<00:09.50>Now <00:10.40>it <00:11.00>looks <00:11.80>as <00:12.40>though <00:13.20>they're <00:14.00>here <00:14.80>to <00:15.40>stay<00:17.20>",
  "[00:18.00]<00:18.00>Oh <00:19.00>I <00:19.60>believe <00:21.00>in <00:21.80>yesterday<00:24.00>",
].join("\n");

const BILINGUAL_TRANSLATION = [
  "[00:01.00]昨日，一切烦恼似乎都如此遥远",
  "[00:09.50]如今看来它们却要留在这里",
  "[00:18.00]哦，我相信昨日的美好",
].join("\n");

export function mediaTrack(preset = "chinese") {
  if (preset === "bilingual") {
    return {
      title: "Yesterday",
      artist: "The Beatles",
      album: "Help!",
      thumbnail: coverArt("#2d5a88", "#1b2838", "Y"),
      trackId: "lab-bilingual",
      playing: true,
      positionMs: 1_500,
      durationMs: 125_000,
      volume: 0.72,
      audioPeak: 0.52,
      sourceApp: "island-lab",
      sourceLabel: "实验台音乐",
      lrc: BILINGUAL_LRC,
      translation: BILINGUAL_TRANSLATION,
    };
  }
  if (preset === "paused") {
    return {
      title: "安和桥",
      artist: "宋冬野",
      album: "安和桥北",
      thumbnail: coverArt("#8f4b2a", "#2c1e18", "安"),
      trackId: "lab-chinese",
      playing: false,
      positionMs: 24_000,
      durationMs: 248_000,
      volume: 0.75,
      audioPeak: 0,
      sourceApp: "island-lab",
      sourceLabel: "实验台音乐",
      lrc: CHINESE_LRC,
      translation: null,
    };
  }
  if (preset === "plain") {
    return {
      title: "纯音乐示例",
      artist: "实验台",
      album: "无歌词专辑",
      thumbnail: coverArt("#2f7a68", "#182d2a", "♪"),
      trackId: "lab-plain",
      playing: true,
      positionMs: 16_000,
      durationMs: 180_000,
      volume: 0.68,
      audioPeak: 0.42,
      sourceApp: "island-lab",
      sourceLabel: "实验台音乐",
      lrc: null,
      translation: null,
    };
  }
  return {
    title: "安和桥",
    artist: "宋冬野",
    album: "安和桥北",
    thumbnail: coverArt("#8f4b2a", "#2c1e18", "安"),
    trackId: "lab-chinese",
    playing: true,
    positionMs: 12_000,
    durationMs: 248_000,
    volume: 0.75,
    audioPeak: 0.48,
    sourceApp: "island-lab",
    sourceLabel: "实验台音乐",
    lrc: CHINESE_LRC,
    translation: null,
  };
}

export function deviceUse(camera = [], microphone = []) {
  return { camera, microphone };
}
