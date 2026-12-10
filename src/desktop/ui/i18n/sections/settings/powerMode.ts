import { isMacOS } from "../../../lib/platform.ts";

export type SettingsPowerModeText = {
  title: string;
  label: string;
  hint: string;
  normal: string;
  normalHint: string;
  smart: string;
  smartHint: string;
  saver: string;
  saverHint: string;
  systemLowPowerActive: string;
};

export const zhCN: SettingsPowerModeText = {
  title: "省电",
  label: "省电模式",
  hint: isMacOS
    ? "系统开启低电量模式时会自动按省电档运行，不会改写这里保存的选择；Agent 状态与审批、消息通知、闹钟、计时器和待办提醒任何档位都不放慢。"
    : "系统开启节电模式时会自动按省电档运行，不会改写这里保存的选择；Agent 状态与审批、消息通知、闹钟、计时器和待办提醒任何档位都不放慢。",
  normal: "正常",
  normalHint: "保持全部后台刷新与完整动效。",
  smart: "智能",
  smartHint: "收起时放慢天气、电池与插件后台刷新，悬停或展开立刻恢复。",
  saver: "省电",
  saverHint: "进一步放慢刷新，减少动画，暂停当前不可见插件的计时器。",
  systemLowPowerActive: isMacOS
    ? "系统低电量模式已开启，当前临时按省电档运行，关闭后恢复你的选择。"
    : "系统节电模式已开启，当前临时按省电档运行，关闭后恢复你的选择。",
};

export const en: SettingsPowerModeText = {
  title: "Power",
  label: "Power mode",
  hint: isMacOS
    ? "Follows macOS Low Power Mode without changing your saved setting. Agent status & approvals, messages, alarms, timers, and to-do reminders never slow down."
    : "Follows Windows Battery Saver without changing your saved setting. Agent status & approvals, messages, alarms, timers, and to-do reminders never slow down.",
  normal: "Normal",
  normalHint: "Keep all background refreshes and full motion.",
  smart: "Smart",
  smartHint: "Slow down weather, battery, and plugin refreshes while collapsed; resume on hover or expand.",
  saver: "Power saver",
  saverHint: "Slow down refreshes further, reduce motion, and pause timers for hidden plugins.",
  systemLowPowerActive: isMacOS
    ? "Low Power Mode is on — temporarily running in Power saver. Your saved choice will resume when it turns off."
    : "Battery Saver is on — temporarily running in Power saver. Your saved choice will resume when it turns off.",
};
