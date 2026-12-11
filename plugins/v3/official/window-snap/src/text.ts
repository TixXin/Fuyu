import type { Locale } from "./locale.ts";
import type { SnapCommand } from "./model.ts";

type NoticeKey = "noWindow" | "oneDisplay" | "needGrant" | "needAccessibility" | "failed";

type Text = {
  title: string;
  commands: Record<SnapCommand, string>;
  notices: Record<NoticeKey, string>;
};

const zhCN: Text = {
  title: "窗口分屏",
  commands: {
    "left-half": "移到左半屏",
    "right-half": "移到右半屏",
    "top-half": "移到上半屏",
    "bottom-half": "移到下半屏",
    "top-left": "移到左上角",
    "top-right": "移到右上角",
    "bottom-left": "移到左下角",
    "bottom-right": "移到右下角",
    maximize: "铺满屏幕",
    center: "移到屏幕中间",
    "next-display": "搬到下一块屏",
    "previous-display": "搬到上一块屏",
  },
  notices: {
    noWindow: "最前面没有能摆的窗口：浮屿自己和系统的窗口不会被移动。",
    oneDisplay: "只连着一块屏幕，没有别的屏可以搬。",
    needGrant: "先在「设置 → 插件 → 窗口分屏」的详情里打开「读取窗口列表」和「移动和分屏窗口」。",
    needAccessibility: "要先在「系统设置 → 隐私与安全性 → 辅助功能」里允许浮屿。",
    failed: "这个窗口没能摆好：",
  },
};

const en: Text = {
  title: "Window snap",
  commands: {
    "left-half": "Snap to the left half",
    "right-half": "Snap to the right half",
    "top-half": "Snap to the top half",
    "bottom-half": "Snap to the bottom half",
    "top-left": "Snap to the top-left quarter",
    "top-right": "Snap to the top-right quarter",
    "bottom-left": "Snap to the bottom-left quarter",
    "bottom-right": "Snap to the bottom-right quarter",
    maximize: "Fill the screen",
    center: "Center on the screen",
    "next-display": "Move to the next display",
    "previous-display": "Move to the previous display",
  },
  notices: {
    noWindow: "There is no window in front to snap: Fuyu's own and system windows are never moved.",
    oneDisplay: "Only one display is connected, so there is nowhere to move it.",
    needGrant: 'Open Settings → Plugins → Window snap and switch on "Read the window list" and "Move and snap windows" in its details.',
    needAccessibility: "Allow Fuyu in System Settings → Privacy & Security → Accessibility first.",
    failed: "That window could not be snapped: ",
  },
};

export const TEXT: Record<Locale, Text> = { "zh-CN": zhCN, en };

export function commandTitle(command: SnapCommand): Record<Locale, string> {
  return { "zh-CN": zhCN.commands[command], en: en.commands[command] };
}

export type { NoticeKey };
