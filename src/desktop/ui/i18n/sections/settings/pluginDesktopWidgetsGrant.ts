export type PluginDesktopWidgetsGrantText = {
  heading: string;
  experimental: string;
  title: string;
  description: string;
  granted: string;
  notGranted: string;
  grant: string;
  revoke: string;
  modalTitle: (name: string) => string;
  riskWarning: string;
  confirm: string;
  cancel: string;
};

export const zhDesktopWidgetsGrant: PluginDesktopWidgetsGrantText = {
  heading: "桌面组件投放",
  experimental: "实验",
  title: "在桌面画布上放置自己的卡片",
  description: "允许该插件通过 fuyu.desktop-widgets/v1 在桌面上放置它自己的组件卡片（最多 8 张，不会挤走已有卡片）。",
  granted: "已允许",
  notGranted: "未允许",
  grant: "允许",
  revoke: "收回",
  modalTitle: (name) => `允许「${name}」在桌面放置卡片`,
  riskWarning: "允许后，该插件最多可以在桌面画布上放置 8 张自己的卡片，随时可以在此处收回。",
  confirm: "确认允许",
  cancel: "取消",
};

export const enDesktopWidgetsGrant: PluginDesktopWidgetsGrantText = {
  heading: "Desktop widget placement",
  experimental: "Experimental",
  title: "Place its own cards on your desktop",
  description: "Lets this plugin place up to 8 of its own widget cards on the desktop canvas via fuyu.desktop-widgets/v1 without moving existing cards.",
  granted: "Allowed",
  notGranted: "Not allowed",
  grant: "Allow",
  revoke: "Take back",
  modalTitle: (name) => `Allow "${name}" to place desktop cards`,
  riskWarning: "Once allowed, this plugin can place up to 8 of its own cards on your desktop canvas. You can take this back anytime.",
  confirm: "Allow",
  cancel: "Cancel",
};
