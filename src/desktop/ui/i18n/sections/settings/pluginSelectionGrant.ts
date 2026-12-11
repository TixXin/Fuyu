export type PluginSelectionGrantText = {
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
  auditHeading: string;
  auditEmpty: string;
  sources: {
    accessibility: string;
    clipboard: string;
  };
  outcomes: {
    succeeded: string;
    empty: string;
    denied: string;
    rateLimited: string;
    blocked: string;
    failed: string;
  };
};

export const zhSelectionGrant: PluginSelectionGrantText = {
  heading: "读取选中文字",
  experimental: "实验",
  title: "选中文字（selection:read）",
  description: "插件可读取当前应用里选中的文字（每 10 秒最多 10 次）。先用系统无障碍接口；取不到时模拟一次复制，读完把剪贴板还原。密码框和密码管理器一律不读。",
  granted: "已授权",
  notGranted: "未授权",
  grant: "授权",
  revoke: "撤销",
  modalTitle: (name) => `允许「${name}」读取选中文字`,
  riskWarning: "风险提示：授权后该插件可在你使用时读取前台应用里选中的文字，可能包含聊天、文档等隐私内容。每次读取都记在下面，可随时撤销。",
  confirm: "确认授权",
  cancel: "取消",
  auditHeading: "最近读取记录",
  auditEmpty: "本次运行还没有读取记录。",
  sources: {
    accessibility: "无障碍接口",
    clipboard: "模拟复制",
  },
  outcomes: {
    succeeded: "已读取",
    empty: "没有选中文字",
    denied: "未授权已拦截",
    rateLimited: "太频繁已拦截",
    blocked: "敏感窗口已跳过",
    failed: "失败",
  },
};

export const enSelectionGrant: PluginSelectionGrantText = {
  heading: "Read selected text",
  experimental: "Experimental",
  title: "Selected text (selection:read)",
  description: "The plugin can read the text selected in the app you are using (at most 10 times per 10s). It asks the system accessibility API first; if that fails it copies once and puts your clipboard back. Password fields and password managers are never read.",
  granted: "Granted",
  notGranted: "Not granted",
  grant: "Grant",
  revoke: "Revoke",
  modalTitle: (name) => `Allow "${name}" to read selected text`,
  riskWarning: "Risk warning: once granted, this plugin can read the text you select in the app in front, which may include private chats or documents. Every read is listed below and you can revoke it at any time.",
  confirm: "Confirm grant",
  cancel: "Cancel",
  auditHeading: "Recent reads",
  auditEmpty: "No reads recorded in this session.",
  sources: {
    accessibility: "accessibility API",
    clipboard: "simulated copy",
  },
  outcomes: {
    succeeded: "Read",
    empty: "Nothing selected",
    denied: "Blocked (not granted)",
    rateLimited: "Blocked (too frequent)",
    blocked: "Skipped (sensitive window)",
    failed: "Failed",
  },
};
