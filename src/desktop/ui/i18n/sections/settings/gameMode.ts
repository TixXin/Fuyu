import { isMacOS } from "../../../lib/platform.ts";
import type { AppToAddProblem } from "../../../lib/settings/gameModeApps.ts";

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
    apps: string;
    appsHint: string;
  };
  apps: {
    title: string;
    hint: string;
    tuckTitle: string;
    tuckHint: string;
    timings: Record<"always" | "filled", string>;
    timingLabel: (name: string) => string;
    tuckOff: string;
    tuckOffHint: string;
    turnOn: string;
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
    problems: Record<AppToAddProblem, string>;
  };
  notFullscreen: {
    title: string;
    titleHint: string;
    hint: string;
    empty: string;
    running: string;
    runningHint: string;
    runningEmpty: string;
    manual: string;
  };
};

export const zhCN: SettingsGameModeText = {
  title: "全屏和游戏",
  hint: "前台是全屏程序时生效，比如游戏、全屏视频和演示。",
  doNotDisturb: "游戏勿扰",
  doNotDisturbHint: "不悬停展开，不抢键盘焦点，不弹消息预览。全屏程序在岛所在的屏幕时，已展开的面板会收起。消息照常接收。",
  autoTuck: "全屏时贴边隐藏",
  autoTuckHint: "全屏程序（游戏、视频、演示）占住岛所在的屏幕时贴到顶部，退出后自动露出。",
  windowTuck: {
    title: "窗口自动贴边",
    hint: "仅贴边避让、不开启勿扰，移到顶边仍可悬停查看；有消息预览或已手动贴边时不会抢占。如果岛置顶遮挡了浏览器标签栏或某个软件的顶栏，请在下方「按应用」添加它并设为「贴边隐藏」，也可在「展开方式」里改用「推屏幕边缘」减少误触。",
    maximized: "前台窗口最大化时自动贴边",
    maximizedHint: "岛所在屏幕的前台窗口最大化时贴到顶部，取消最大化或切离后恢复。",
    browser: "浏览器在前台时自动贴边",
    browserHint: "浏览器窗口位于岛所在屏幕前台时贴到顶部，切离后恢复。",
    apps: "指定的软件在前台时自动贴边",
    appsHint: "名单里选了贴边的软件在岛所在的屏幕前台时贴边，切离后恢复。它没占满屏幕时，鼠标移到边上岛会滑出来，悬停和点击照你平时的设置展开；全屏或最大化时不会。",
  },
  apps: {
    title: "按应用",
    hint: "和「贴边隐藏」页里的是同一份名单，在哪边改都一样。若常驻置顶遮挡了特定软件的标题栏或标签页，建议在这里添加该软件并设为「贴边隐藏」；切到别的应用后会自动恢复。名单里的应用默认一到前台就生效，也可以改成只在它全屏、最大化时。应用没占满屏幕时，勿扰只是不弹消息，悬停和点击照常。",
    tuckTitle: "指定的软件",
    tuckHint: "和「全屏与省电」页的「按应用」是同一份名单，在哪边改都一样。",
    timings: { always: "在前台就生效", filled: "只在全屏、最大化时" },
    timingLabel: (name) => `${name} 什么时候生效`,
    tuckOff: "名单里的应用现在不会让岛贴边",
    tuckOffHint: "「贴边隐藏」页里的「指定的软件在前台时自动贴边」没有打开。勿扰照常生效。",
    turnOn: "打开",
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
    manualHint: isMacOS ? "输入活动监视器里的进程名，回车加入。" : "输入任务管理器「详细信息」里的进程名，比如 cs2.exe，回车加入。也可以粘贴程序的完整路径。",
    manualPlaceholder: isMacOS ? "steam_osx" : "cs2.exe",
    problems: {
      unusable: isMacOS ? "这不是进程名，没有加入。请填活动监视器里的名字，比如 steam_osx。" : "这不是程序的文件名，没有加入。请填 cs2.exe 这样的名字，或者 .exe 文件的完整路径。",
      listed: "名单里已经有这个应用。",
      full: "名单满了，最多 50 个。先移除一个再加。",
    },
  },
  notFullscreen: {
    title: "不当全屏",
    titleHint: "给最大化以后岛就消失的程序用。独占全屏的游戏不受影响。",
    hint: "名单里的应用铺满屏幕时按最大化窗口处理，岛留着，也不因此进入勿扰。同一个应用也在「按应用」里时，「按应用」选的做法照常生效。",
    empty: "名单是空的。从下面正在运行的程序里点一个，或者输入进程名。",
    running: "正在运行的程序",
    runningHint: "点一下加进名单。只列开着窗口的程序，不含微软商店应用。",
    runningEmpty: "没有可以加的程序。先打开要加的程序，再点刷新。",
    manual: "按进程名添加",
  },
};

export const en: SettingsGameModeText = {
  title: "Full screen and games",
  hint: "Applies while a full-screen app is in front, such as a game, a full-screen video or slides.",
  doNotDisturb: "Do not disturb in games",
  doNotDisturbHint: "No opening on hover, no taking the keyboard focus, and no message pop-ups. An open panel closes when the full-screen app is on the island's screen. Messages still arrive.",
  autoTuck: "Tuck away in full screen",
  autoTuckHint: "Tucks to the top edge while a full-screen app (a game, a video, slides) fills the island's screen, and slides back out afterwards.",
  windowTuck: {
    title: "Window auto-tuck",
    hint: "Tucks without do-not-disturb so top-edge hover still peeks; yields to full-screen games, message previews and manual tucking. If the always-on-top island covers browser tabs or an app's title bar, add it under By app below and choose Tuck away; you can also switch Expand trigger to Push screen edge to prevent accidental opens.",
    maximized: "Tuck when the front window is maximized",
    maximizedHint: "Tucks to the top edge while the foreground window on the island's screen is maximized, and restores afterwards.",
    browser: "Tuck while a browser is in front",
    browserHint: "Tucks to the top edge while a browser is active on the island's screen, and restores when you switch away.",
    apps: "Tuck while a chosen app is in front",
    appsHint: "Tucks away while an app set to tuck on the list is active on the island's screen, and restores when you switch away. While the app is in a window, the island slides out when the pointer reaches the edge, and hovering and clicking open it as usual. It stays hidden while the app is full screen or maximized.",
  },
  apps: {
    title: "By app",
    hint: "This is the same list as on the Tucking page. When the always-on-top island covers a specific app's title bar or tabs, add it here and set it to Tuck away; it restores when you switch away. Applies as soon as an app on the list is in front, or only while it is full screen or maximized if you choose so. While the app is in a window, do not disturb only holds back message pop-ups. Hovering and clicking work as usual.",
    tuckTitle: "Chosen apps",
    tuckHint: "This is the same list as By app on the Full screen and power page. A change on either page counts for both.",
    timings: { always: "Whenever in front", filled: "Only full screen or maximized" },
    timingLabel: (name) => `When ${name} counts`,
    tuckOff: "Apps on the list don't tuck the island now",
    tuckOffHint: "“Tuck while a chosen app is in front” is off on the Tucking page. Do not disturb still works.",
    turnOn: "Turn on",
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
    manualHint: isMacOS ? "Type the process name from Activity Monitor and press Enter." : "Type the process name from the Details tab of Task Manager, such as cs2.exe, and press Enter. You can also paste the full path of the program.",
    manualPlaceholder: isMacOS ? "steam_osx" : "cs2.exe",
    problems: {
      unusable: isMacOS ? "Not added: this is not a process name. Use the name in Activity Monitor, such as steam_osx." : "Not added: this is not a program file. Use a name such as cs2.exe, or the full path of an .exe file.",
      listed: "This app is already on the list.",
      full: "The list is full (50 apps). Remove one first.",
    },
  },
  notFullscreen: {
    title: "Not full screen",
    titleHint: "For apps that make the island disappear when you maximize them. Games in exclusive full screen are not affected.",
    hint: "When an app on this list fills the screen, it counts as a maximized window: the island stays and do not disturb does not turn on for it. If the app is also under By app, what you chose there still applies.",
    empty: "The list is empty. Pick a running app below or type a process name.",
    running: "Running apps",
    runningHint: "Click one to add it. Only apps with an open window show up, without Microsoft Store apps.",
    runningEmpty: "Nothing to add. Open the app you want, then click Refresh.",
    manual: "Add by process name",
  },
};
