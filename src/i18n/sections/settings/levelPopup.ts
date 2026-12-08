export type SettingsLevelPopupText = {
  title: string;
  popup: string;
  popupHint: string;
  popupHintMac: string;
  hideNativeOsd: string;
  hideNativeOsdHint: string;
};

export const zhCN: SettingsLevelPopupText = {
  title: "音量与亮度",
  popup: "调节时在小岛上显示",
  popupHint: "用键盘、任务栏或其他程序调音量或屏幕亮度时，收起的小岛显示当前大小，1.5 秒后恢复。亮度只支持笔记本自带的屏幕。",
  popupHintMac: "用键盘、控制中心或其他程序调音量或屏幕亮度时，收起的小岛显示当前大小，1.5 秒后恢复。亮度只支持 Mac 自带的屏幕。",
  hideNativeOsd: "隐藏 Windows 原生音量与亮度弹窗",
  hideNativeOsdHint: "按键盘音量或亮度键时隐藏系统自带弹层，避免与小岛同时出现双弹窗；关闭开关、退出浮屿或异常重启后自动恢复系统原生弹层。",
};

export const en: SettingsLevelPopupText = {
  title: "Volume and brightness",
  popup: "Show changes on the island",
  popupHint: "When the volume or screen brightness changes, from the keyboard, the taskbar or another app, the collapsed island shows the new level for 1.5 seconds. Brightness works for a laptop's built-in screen only.",
  popupHintMac: "When the volume or screen brightness changes, from the keyboard, Control Center or another app, the collapsed island shows the new level for 1.5 seconds. Brightness works for the Mac's built-in screen only.",
  hideNativeOsd: "Hide Windows native volume and brightness OSD",
  hideNativeOsdHint: "Hides the built-in Windows volume and brightness overlay so only the island appears when pressing hardware keys. Automatically restores the native overlay when turned off, on exit, or on next launch after a crash.",
};
