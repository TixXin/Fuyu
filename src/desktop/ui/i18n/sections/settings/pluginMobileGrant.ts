export type MobileGrantLevelText = { title: string; description: string };
export type MobileBuiltinGrantText = { title: string; read: MobileGrantLevelText; act: MobileGrantLevelText };

export type PluginMobileGrantText = {
  heading: string;
  intro: string;
  phoneOnlyOff: string;
  empty: string;
  granted: string;
  notGranted: string;
  grant: string;
  revoke: string;
  revokeAll: string;
  builtinTag: string;
  clipboard: { title: string; write: MobileGrantLevelText; control: MobileGrantLevelText };
  desktop: { title: string; control: MobileGrantLevelText };
  media: MobileBuiltinGrantText;
  system: MobileBuiltinGrantText;
  timers: MobileBuiltinGrantText;
  files: MobileBuiltinGrantText;
  actions: MobileBuiltinGrantText;
  levels: { read: MobileGrantLevelText; write: MobileGrantLevelText; control: MobileGrantLevelText };
  modalTitle: (name: string, level: string) => string;
  controlWarning: string;
  confirm: string;
  cancel: string;
  auditHeading: string;
  auditEmpty: string;
  auditShowAll: (count: number) => string;
  auditLine: (device: string, owner: string, method: string) => string;
  outcomes: { succeeded: string; denied: string; rateLimited: string; failed: string };
};

export const zhMobileGrant: PluginMobileGrantText = {
  heading: "哪些插件能上手机",
  intro: "已配对的手机按这里的授权使用电脑上的插件。所有已配对手机共用一份授权；写和控制操作会限速并记下来。",
  phoneOnlyOff: "只能在电脑上打开，手机上只能关。",
  empty: "还没有声明了上手机的插件。",
  granted: "已允许",
  notGranted: "未允许",
  grant: "允许",
  revoke: "收回",
  revokeAll: "全部收回",
  builtinTag: "内置",
  clipboard: {
    title: "剪贴板",
    write: { title: "看复制历史、发文字到电脑", description: "手机能看电脑上复制过的文字（密码、验证码等敏感条目不传），也能把文字放进电脑剪贴板。" },
    control: { title: "粘到电脑光标处", description: "手机发来的文字直接打进电脑当前窗口。每次都会在岛上提示。" },
  },
  desktop: {
    title: "桌面视图",
    control: { title: "看窗口、点按钮", description: "手机能列出这台电脑的窗口，按需截图，点里面的按钮、往输入框填字。还要在本插件的「桌面操控」里允许；每次截图和点按都会在岛上提示，手机上随时能急停。" },
  },
  media: {
    title: "正在播放",
    read: { title: "看正在播放", description: "手机能看电脑上正在放的歌名、歌手和进度。" },
    act: { title: "暂停和切歌", description: "手机能播放、暂停、切上一首或下一首、拖进度。" },
  },
  system: {
    title: "声音与屏幕",
    read: { title: "看音量和亮度", description: "手机能看电脑的音量、亮度、当前输出设备和防休眠状态。" },
    act: { title: "调音量、亮度和防休眠", description: "手机能调音量和亮度、静音、换输出设备、开关防休眠。每次都会在岛上提示。" },
  },
  timers: {
    title: "计时器",
    read: { title: "看计时器", description: "手机能看电脑上的计时器和剩余时间。" },
    act: { title: "开和改计时器", description: "手机能开、暂停、继续、加时和删除计时器，关掉正在响的铃。" },
  },
  files: {
    title: "文件中转",
    read: { title: "看文件架、取文件", description: "手机能看文件架上的文件名、大小和时间，把文件取到手机。" },
    act: { title: "把文件放到电脑", description: "手机能把照片、视频和文件放到电脑的文件架上。" },
  },
  actions: {
    title: "动作",
    read: { title: "看动作列表", description: "手机能看电脑上有哪些动作。" },
    act: { title: "运行动作", description: "手机能运行电脑上的动作，动作可能打开应用或改别的应用里的东西。每次都会在岛上提示。" },
  },
  levels: {
    read: { title: "只读", description: "看数据、收更新。" },
    write: { title: "可写", description: "改浮屿自己的数据，不碰别的应用。" },
    control: { title: "能控制电脑", description: "影响别的应用或系统。每次都会在岛上提示。" },
  },
  modalTitle: (name, level) => `允许手机通过「${name}」${level}`,
  controlWarning: "打开后，已配对的手机能操作这台电脑上的其他应用。每次操作都会在岛上提示、记进下方记录，随时可以在这里收回。",
  confirm: "确认允许",
  cancel: "取消",
  auditHeading: "最近手机操作",
  auditEmpty: "本次运行还没有手机的写或控制操作。",
  auditShowAll: (count) => `显示全部 ${count} 条`,
  auditLine: (device, owner, method) => `${device} · ${owner} · ${method}`,
  outcomes: { succeeded: "已执行", denied: "未授权已拦截", rateLimited: "太频繁已拦截", failed: "执行失败" },
};

export const enMobileGrant: PluginMobileGrantText = {
  heading: "Plugins on the phone",
  intro: "Paired phones use plugins on this computer as allowed here. All paired phones share these grants; writes and control actions are rate limited and recorded.",
  phoneOnlyOff: "Only this computer can turn these on; a phone can only turn them off.",
  empty: "No plugin offers anything to the phone yet.",
  granted: "Allowed",
  notGranted: "Not allowed",
  grant: "Allow",
  revoke: "Revoke",
  revokeAll: "Revoke all",
  builtinTag: "Built-in",
  clipboard: {
    title: "Clipboard",
    write: { title: "See copy history, send text here", description: "The phone sees text copied on this computer (passwords, codes and other sensitive items are never sent) and can put text on its clipboard." },
    control: { title: "Paste at the cursor", description: "Text from the phone is typed into the active window. The island shows each time." },
  },
  desktop: {
    title: "Desktop view",
    control: { title: "See windows, press buttons", description: "The phone lists this computer's windows, captures one when asked, presses its buttons and fills its text fields. Desktop control must also be allowed for this plugin. The island shows each capture and press, and the phone can stop it at any time." },
  },
  media: {
    title: "Now playing",
    read: { title: "See what's playing", description: "The phone sees the song, artist and progress playing on this computer." },
    act: { title: "Pause and skip", description: "The phone can play, pause, skip to the previous or next track and seek." },
  },
  system: {
    title: "Sound and screen",
    read: { title: "See volume and brightness", description: "The phone sees the volume, brightness, audio output and keep-awake state." },
    act: { title: "Change volume, brightness and keep awake", description: "The phone can change volume and brightness, mute, switch the audio output and turn keep awake on or off. The island shows each time." },
  },
  timers: {
    title: "Timers",
    read: { title: "See timers", description: "The phone sees the timers on this computer and the time left." },
    act: { title: "Start and change timers", description: "The phone can start, pause, resume, extend and remove timers, and stop a ringing alarm." },
  },
  files: {
    title: "File shelf",
    read: { title: "See the shelf, fetch files", description: "The phone sees the names, sizes and times of files on the shelf and can fetch them." },
    act: { title: "Put files on this computer", description: "The phone can put photos, videos and files on this computer's file shelf." },
  },
  actions: {
    title: "Actions",
    read: { title: "See the action list", description: "The phone sees which actions this computer has." },
    act: { title: "Run actions", description: "The phone can run this computer's actions, which may open apps or change things in other apps. The island shows each time." },
  },
  levels: {
    read: { title: "Read", description: "See data and get updates." },
    write: { title: "Write", description: "Change Fuyu's own data, nothing in other apps." },
    control: { title: "Control this computer", description: "Affect other apps or the system. The island shows each time." },
  },
  modalTitle: (name, level) => `Let the phone use "${name}": ${level}`,
  controlWarning: "Paired phones will be able to act on other apps on this computer. The island shows every action, each is recorded below, and you can revoke it here at any time.",
  confirm: "Allow",
  cancel: "Cancel",
  auditHeading: "Recent phone actions",
  auditEmpty: "No writes or control actions from a phone since Fuyu started.",
  auditShowAll: (count) => `Show all ${count}`,
  auditLine: (device, owner, method) => `${device} · ${owner} · ${method}`,
  outcomes: { succeeded: "Done", denied: "Blocked: not allowed", rateLimited: "Blocked: too frequent", failed: "Failed" },
};
