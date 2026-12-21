export const PROGRESS = {
  triage: "进度/待分诊",
  todo: "进度/待做",
  doing: "进度/进行中",
  you: "进度/等你",
  review: "进度/待合入",
  merged: "进度/已合入",
  stuck: "进度/卡住",
};

export const MODE = {
  mac: "模式/Mac 会话",
  windows: "模式/Windows 会话",
  autopilot: "模式/自动驾驶",
  cloud: "模式/云端代理",
  script: "模式/本机脚本",
  human: "模式/人工",
};

export const PROGRESS_PREFIX = "进度/";
export const MODE_PREFIX = "模式/";
export const EXTERNAL_LABELS = new Set([MODE.autopilot]);

export const UNTRACKED_LABELS = new Set(["contributors-showcase"]);

export const TRIGGERS = {
  stuck: "claude-stuck",
  cloud: "claude-fix",
  script: ["fix-mac", "fix-win", "fix-local"],
};

export const LABELS = [
  { name: PROGRESS.triage, color: "fbca04", description: "还没人看过、没建任务 / Not triaged yet" },
  { name: PROGRESS.todo, color: "c5def5", description: "已建任务，没人认领 / Planned, nobody on it" },
  { name: PROGRESS.doing, color: "1d76db", description: "有会话或代理在做 / A session or agent is on it" },
  { name: PROGRESS.you, color: "f9a03f", description: "等维护者本人：实测、回答或验收 / Waiting on the maintainer" },
  { name: PROGRESS.review, color: "8250df", description: "做完了，等合入 main / Done, waiting to merge" },
  { name: PROGRESS.merged, color: "0e8a16", description: "已合入 main，待回复并关闭 / Merged, reply and close" },
  { name: PROGRESS.stuck, color: "b60205", description: "代理没修成，说明在评论里 / The agent got stuck" },
  { name: MODE.mac, color: "bfe5bf", description: "Mac 上的会话在做 / A session on the Mac" },
  { name: MODE.windows, color: "a2d2ff", description: "Windows 上的会话在做 / A session on Windows" },
  { name: MODE.autopilot, color: "5319e7", description: "浮汐自动驾驶在做 / Fuxi autopilot" },
  { name: MODE.cloud, color: "7057ff", description: "claude-fix 工作流在云端做 / Cloud agent via claude-fix" },
  { name: MODE.script, color: "0e8a16", description: "浮汐交给本机修复脚本 / Local fix script" },
  { name: MODE.human, color: "e99695", description: "维护者本人在做 / The maintainer" },
];

export const MACHINES = {
  "tixxindemacbook-air": "mac",
  tixxindeair: "mac",
  "desktop-1td3u0t": "windows",
  "tixxin-computer": "windows",
};

export function platformOf(host) {
  const name = String(host ?? "").trim().toLowerCase();
  if (!name) return null;
  if (MACHINES[name]) return MACHINES[name];
  if (/macbook|imac|mac-?mini|mbp|-mac$|^mac-/.test(name)) return "mac";
  if (/^desktop-|^laptop-|^win|-pc$/.test(name)) return "windows";
  return null;
}
