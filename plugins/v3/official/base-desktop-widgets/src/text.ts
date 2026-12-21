import type { Locale } from "./locale.ts";
import type { StarterWidgetKey } from "./types.ts";

export type BaseWidgetsCopy = {
  title: string;
  formsRowTitle: string;
  formsEmptyHint: string;
  enableTitle: string;
  enableHint: string;
  unsupportedHint: string;
  offTitle: string;
  offDescription: string;
  offEnableAction: string;
  monitorTitle: string;
  monitorAuto: string;
  primaryBadge: string;
  opacityTitle: string;
  lockTitle: string;
  lockHint: string;
  widgetsHeading: string;
  pluginWidgetHint: (pluginId: string) => string;
  presetsHeading: string;
  presetPlaceholder: string;
  savePresetAction: string;
  applyPresetAction: string;
  deletePresetAction: string;
  presetCount: (count: number) => string;
  noPresetsHint: string;
  resetLayout: string;
  resetDone: string;
  starters: Record<StarterWidgetKey, { label: string; hint: string }>;
};

export const TEXT: Record<Locale, BaseWidgetsCopy> = {
  "zh-CN": {
    title: "桌面组件",
    formsRowTitle: "桌面组件",
    formsEmptyHint: "还没选要显示的组件，在「外观 → 桌面组件」里勾选。",
    enableTitle: "在桌面上显示组件",
    enableHint: "关闭时不创建窗口、不占内存；空白桌面点击照常穿透，不抢占输入焦点。",
    unsupportedHint: "当前系统暂不支持桌面组件桌面层。",
    offTitle: "桌面组件已关闭",
    offDescription: "开启后可把待办、天气、日历和插件小组件添加到桌面。",
    offEnableAction: "立即开启",
    monitorTitle: "显示屏幕",
    monitorAuto: "自动跟随主屏",
    primaryBadge: "主屏",
    opacityTitle: "卡片不透明度",
    lockTitle: "锁定桌面位置",
    lockHint: "锁定后隐藏拖动与移除手柄，防止误触挪动卡片。",
    widgetsHeading: "桌面展示的组件",
    pluginWidgetHint: (pluginId) => `来自插件 ${pluginId}`,
    presetsHeading: "相对比例布局预设",
    presetPlaceholder: "输入预设名称（如：工作双屏）",
    savePresetAction: "保存当前布局",
    applyPresetAction: "套用",
    deletePresetAction: "删除",
    presetCount: (count) => `${count} 张卡片`,
    noPresetsHint: "保存当前排布后，切换不同分辨率屏幕也能按相对锚点与比例还原。",
    resetLayout: "恢复默认排布",
    resetDone: "已恢复默认位置",
    starters: {
      todos: { label: "今天的待办", hint: "查看待办并单击勾选，点添加会展开岛" },
      nextMeeting: { label: "下一个会议", hint: "倒计时与下一场日程，一键跳转或入会" },
      monthCalendar: { label: "月历", hint: "桌面常驻整月日历与今日日程标记" },
      timer: { label: "计时器", hint: "查看运行中计时器或一键开启快捷倒计时" },
      systemStatus: { label: "系统监控", hint: "实时 CPU 与内存占用，遮挡自动停采省电" },
    },
  },
  en: {
    title: "Desktop widgets",
    formsRowTitle: "Desktop widgets",
    formsEmptyHint: "No widgets picked yet. Choose them under Appearance → Desktop widgets.",
    enableTitle: "Show widgets on desktop",
    enableHint: "Uses zero memory when off; blank desktop areas stay click-through and never steal focus.",
    unsupportedHint: "Desktop widgets are not supported on this platform yet.",
    offTitle: "Desktop widgets are off",
    offDescription: "Turn on to add todos, weather, calendar, and plugin widgets to your desktop.",
    offEnableAction: "Turn on",
    monitorTitle: "Target display",
    monitorAuto: "Follow primary display",
    primaryBadge: "Primary",
    opacityTitle: "Card opacity",
    lockTitle: "Lock widget positions",
    lockHint: "Hide drag and remove handles to prevent accidental moves.",
    widgetsHeading: "Widgets on desktop",
    pluginWidgetHint: (pluginId) => `From plugin ${pluginId}`,
    presetsHeading: "Layout presets",
    presetPlaceholder: "Preset name (e.g. Dual-display work)",
    savePresetAction: "Save layout",
    applyPresetAction: "Apply",
    deletePresetAction: "Delete",
    presetCount: (count) => `${count} cards`,
    noPresetsHint: "Saved presets store relative anchors and proportions so layouts adapt across screen sizes.",
    resetLayout: "Reset layout",
    resetDone: "Layout reset",
    starters: {
      todos: { label: "Today's todos", hint: "Check off tasks directly; adding opens the island" },
      nextMeeting: { label: "Next meeting", hint: "Countdown and upcoming schedule with quick join" },
      monthCalendar: { label: "Month calendar", hint: "Full month view with today's event markers" },
      timer: { label: "Timer", hint: "Track active timers or start a quick countdown" },
      systemStatus: { label: "System status", hint: "Live CPU and memory usage; pauses when covered" },
    },
  },
};
