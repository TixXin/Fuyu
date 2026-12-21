export type SettingsDesktopFormsText = {
  title: string;
  island: string;
  islandHint: string;
  islandOff: string;
  islandOffMac: string;
  confirm: string;
  confirmMac: string;
  confirmSilent: string;
  confirmAction: string;
  switchFailed: string;
  notificationsTitle: string;
  notificationsMissing: string;
  notificationsAllow: string;
  widgets: string;
  widgetsEmpty: string;
  widgetsInstallHint: string;
  widgetsInstallAction: string;
  widgetsInstalling: string;
  sideDocks: string;
  sideDocksHint: string;
  trayLocked: string;
};

export const zhCN: SettingsDesktopFormsText = {
  title: "桌面上显示什么",
  island: "灵动岛",
  islandHint: "关掉后岛的窗口会真正退出，不占内存；提醒、计时、同步和 AI 会话监控照常在后台运行。只对这台电脑生效，不会同步到别的设备。",
  islandOff: "岛已关掉，提醒改用系统通知。打开这个开关，或点托盘里的「显示岛屿」，岛就回来。",
  islandOffMac: "岛已关掉，提醒改用系统通知。打开这个开关，或点菜单栏图标里的「显示岛屿」，岛就回来。",
  confirm: "关掉后，提醒和消息改用系统通知；没连手机时，AI 的审批和提问回到终端里处理；音量、大写锁定这类提示不再显示。随时能从托盘或这里重新打开。",
  confirmMac: "关掉后，提醒和消息改用系统通知；没连手机时，AI 的审批和提问回到终端里处理；音量、大写锁定这类提示不再显示。随时能从菜单栏图标或这里重新打开。",
  confirmSilent: "系统现在不允许浮屿发通知，直接关掉会收不到提醒，建议先去允许。",
  confirmAction: "关掉灵动岛",
  switchFailed: "没能切换灵动岛，请再试一次。",
  notificationsTitle: "系统通知",
  notificationsMissing: "系统还没允许浮屿发通知，岛关着时会收不到提醒。",
  notificationsAllow: "去允许",
  widgets: "桌面组件",
  widgetsEmpty: "还没选要显示的组件，在「位置与尺寸」里选。",
  widgetsInstallHint: "由官方插件提供，安装后即可将待办、天气、日历等组件卡片固定在桌面上。",
  widgetsInstallAction: "安装",
  widgetsInstalling: "正在安装…",
  sideDocks: "侧边翼",
  sideDocksHint: "屏幕左右两边的抽屉面板。放哪些页面、左右分别开不开，在「侧边翼」页里设置。",
  trayLocked: "灵动岛关着时要靠这个图标打开浮屿，不能隐藏。",
};

export const en: SettingsDesktopFormsText = {
  title: "What's on your desktop",
  island: "Island",
  islandHint: "Turning it off really closes the island window and frees its memory. Reminders, timers, sync and AI session tracking keep running in the background. This applies to this computer only and isn't synced.",
  islandOff: "The island is off and reminders use system notifications. Turn this on, or choose Show Island from the tray, to bring it back.",
  islandOffMac: "The island is off and reminders use system notifications. Turn this on, or choose Show Island from the menu bar icon, to bring it back.",
  confirm: "Reminders and messages will use system notifications. Without a connected phone, AI approvals and questions go back to the terminal. Volume and Caps Lock hints stop showing. You can turn it back on here or from the tray.",
  confirmMac: "Reminders and messages will use system notifications. Without a connected phone, AI approvals and questions go back to the terminal. Volume and Caps Lock hints stop showing. You can turn it back on here or from the menu bar icon.",
  confirmSilent: "Fuyu isn't allowed to send notifications right now, so you would miss reminders. Allow them first.",
  confirmAction: "Turn off the island",
  switchFailed: "Couldn't switch the island. Try again.",
  notificationsTitle: "System notifications",
  notificationsMissing: "Fuyu isn't allowed to send notifications yet, so reminders won't reach you while the island is off.",
  notificationsAllow: "Allow",
  widgets: "Desktop widgets",
  widgetsEmpty: "No widgets picked yet. Choose them under Position and size.",
  widgetsInstallHint: "Provided as an official plugin. Install it to pin todos, weather, calendar and plugin cards onto your desktop.",
  widgetsInstallAction: "Install",
  widgetsInstalling: "Installing…",
  sideDocks: "Side docks",
  sideDocksHint: "Drawer panels at the left and right edges of the screen. Pick their pages, or turn on one side only, on the Side docks page.",
  trayLocked: "This icon is how you open Fuyu while the island is off, so it can't be hidden.",
};
