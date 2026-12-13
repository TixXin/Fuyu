import type { BuiltinGestureAction, CollapsedGestureSlot } from "../../../lib/collapsed-gestures/types";

export type SettingsCollapsedGesturesText = {
  title: string;
  hint: string;
  slots: Record<CollapsedGestureSlot, string>;
  builtinActions: Record<BuiltinGestureAction, string>;
  pluginCommandLabel: (title: string, pluginId: string) => string;
  missingPluginCommand: (pluginId: string, commandId: string) => string;
};

export const zhCN: SettingsCollapsedGesturesText = {
  title: "收起条手势",
  hint: "在岛屿收起状态下，双击、中键点击或滚动滚轮可触发内置快捷动作或任意已启用插件的命令。",
  slots: {
    doubleClick: "双击收起条",
    middleClick: "中键点击收起条",
    wheelUp: "滚轮向上",
    wheelDown: "滚轮向下",
  },
  builtinActions: {
    none: "无（关闭）",
    "toggle-expand": "展开岛屿",
    "media-play-pause": "播放 / 暂停音乐",
    "media-previous": "上一曲",
    "media-next": "下一曲",
    "open-search": "打开搜索",
    screenshot: "开始截图",
    "volume-up": "音量增加",
    "volume-down": "音量减少",
  },
  pluginCommandLabel: (title, pluginId) => `${title}（${pluginId}）`,
  missingPluginCommand: (pluginId, commandId) => `已停用命令：${pluginId} / ${commandId}`,
};

export const en: SettingsCollapsedGesturesText = {
  title: "Collapsed bar gestures",
  hint: "Trigger a built-in action or any enabled plugin command by double-clicking, middle-clicking, or scrolling on the collapsed bar.",
  slots: {
    doubleClick: "Double-click bar",
    middleClick: "Middle-click bar",
    wheelUp: "Scroll wheel up",
    wheelDown: "Scroll wheel down",
  },
  builtinActions: {
    none: "None (Off)",
    "toggle-expand": "Expand island",
    "media-play-pause": "Play / Pause music",
    "media-previous": "Previous track",
    "media-next": "Next track",
    "open-search": "Open search",
    screenshot: "Start screenshot",
    "volume-up": "Volume up",
    "volume-down": "Volume down",
  },
  pluginCommandLabel: (title, pluginId) => `${title} (${pluginId})`,
  missingPluginCommand: (pluginId, commandId) => `Unavailable command: ${pluginId} / ${commandId}`,
};
