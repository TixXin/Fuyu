import { isMacOS } from "../../../lib/platform.ts";

export type SettingsGameModeText = {
  title: string;
  hint: string;
  doNotDisturb: string;
  doNotDisturbHint: string;
  autoTuck: string;
  autoTuckHint: string;
  windowTuck: {
    title: string;
    hint: string;
    maximized: string;
    maximizedHint: string;
    browser: string;
    browserHint: string;
  };
  apps: {
    title: string;
    hint: string;
    empty: string;
    actions: Record<"both" | "tuck" | "quiet", string>;
    actionLabel: (name: string) => string;
    remove: (name: string) => string;
    recent: string;
    recentHint: string;
    recentEmpty: string;
    refresh: string;
    add: (name: string) => string;
    manual: string;
    manualHint: string;
    manualPlaceholder: string;
  };
};

export const zhCN: SettingsGameModeText = {
  title: "全屏和游戏",
  hint: "前台是全屏程序时生效，比如游戏、全屏视频和演示。",
  doNotDisturb: "游戏勿扰",
  doNotDisturbHint: "不悬停展开，不抢键盘焦点，不弹消息预览。全屏程序在岛所在的屏幕时，已展开的面板会收起。消息照常接收。",
  autoTuck: "游戏时贴边隐藏",
  autoTuckHint: "全屏程序占住岛所在的屏幕时贴到顶部，退出后自动露出。",
  windowTuck: {
    title: "窗口自动贴边",
    hint: "仅贴边避让、不开启勿扰，移到顶边仍可悬停查看；有消息预览或已手动贴边时不会抢占。",
    maximized: "前台窗口最大化时自动贴边",
    maximizedHint: "岛所在屏幕的前台窗口最大化时贴到顶部，取消最大化或切离后恢复。",
    browser: "浏览器在前台时自动贴边",
    browserHint: "浏览器窗口位于岛所在屏幕前台时贴到顶部，切离后恢复。",
  },
  apps: {
    title: "按应用",
    hint: "名单里的应用在前台时生效，不用全屏；切到别的应用后恢复。和上面的全屏规则同时生效。",
    empty: "名单是空的。从下面最近用过的应用里点一个，或者手动输入。",
    actions: { both: "贴边并勿扰", tuck: "贴边隐藏", quiet: "只勿扰" },
    actionLabel: (name) => `${name} 在前台时`,
    remove: (name) => `从名单移除 ${name}`,
    recent: "最近用过的应用",
    recentHint: "点一下加进名单。只列浮屿开着时切到过前台的应用。",
    recentEmpty: "还没有记录。先切到要加的应用，再回来点刷新。",
    refresh: "刷新",
    add: (name) => `把 ${name} 加进名单`,
    manual: "手动添加",
    manualHint: isMacOS ? "输入活动监视器里的进程名，回车加入。" : "输入任务管理器「详细信息」里的进程名，比如 cs2.exe，回车加入。",
    manualPlaceholder: isMacOS ? "steam_osx" : "cs2.exe",
  },
};

export const en: SettingsGameModeText = {
  title: "Full screen and games",
  hint: "Applies while a full-screen app is in front, such as a game, a full-screen video or slides.",
  doNotDisturb: "Do not disturb in games",
  doNotDisturbHint: "No opening on hover, no taking the keyboard focus, and no message pop-ups. An open panel closes when the full-screen app is on the island's screen. Messages still arrive.",
  autoTuck: "Tuck away during games",
  autoTuckHint: "Tucks to the top edge while a full-screen app fills the island's screen, and slides back out afterwards.",
  windowTuck: {
    title: "Window auto-tuck",
    hint: "Tucks without do-not-disturb so top-edge hover still peeks; yields to full-screen games, message previews and manual tucking.",
    maximized: "Tuck when the front window is maximized",
    maximizedHint: "Tucks to the top edge while the foreground window on the island's screen is maximized, and restores afterwards.",
    browser: "Tuck while a browser is in front",
    browserHint: "Tucks to the top edge while a browser is active on the island's screen, and restores when you switch away.",
  },
  apps: {
    title: "By app",
    hint: "Applies while an app on the list is in front, full screen or not, and stops when you switch away. Works alongside the full-screen rules above.",
    empty: "The list is empty. Pick a recently used app below or type a process name.",
    actions: { both: "Tuck and do not disturb", tuck: "Tuck away", quiet: "Do not disturb" },
    actionLabel: (name) => `While ${name} is in front`,
    remove: (name) => `Remove ${name} from the list`,
    recent: "Recently used apps",
    recentHint: "Click one to add it. Only apps you switched to while Fuyu was running show up.",
    recentEmpty: "Nothing yet. Switch to the app you want, come back and click Refresh.",
    refresh: "Refresh",
    add: (name) => `Add ${name} to the list`,
    manual: "Add by name",
    manualHint: isMacOS ? "Type the process name from Activity Monitor and press Enter." : "Type the process name from the Details tab of Task Manager, such as cs2.exe, and press Enter.",
    manualPlaceholder: isMacOS ? "steam_osx" : "cs2.exe",
  },
};
