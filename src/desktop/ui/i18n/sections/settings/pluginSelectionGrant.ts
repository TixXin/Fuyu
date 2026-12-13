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
  title: "读取你选中的文字",
  description: "读取你在当前应用里选中的文字。有的应用直接读不到，它会替你复制一下，再把剪贴板恢复原样。密码框和密码管理器一律不读。",
  granted: "已允许",
  notGranted: "未允许",
  grant: "允许",
  revoke: "收回",
  modalTitle: (name) => `允许「${name}」读取选中文字`,
  riskWarning: "选中的文字可能是聊天、文档这类隐私内容。每次读取都有记录，随时可以收回。",
  confirm: "确认允许",
  cancel: "取消",
  auditHeading: "最近读取记录",
  sources: {
    accessibility: "直接读取",
    clipboard: "复制后读取",
  },
  outcomes: {
    succeeded: "已读取",
    empty: "没有选中文字",
    denied: "没允许，已拦下",
    rateLimited: "太频繁，已拦下",
    blocked: "敏感窗口已跳过",
    failed: "失败",
  },
};

export const enSelectionGrant: PluginSelectionGrantText = {
  heading: "Read selected text",
  experimental: "Experimental",
  title: "Read the text you select",
  description: "Reads the text you select in the app you are using. Some apps only give it by copying, so it copies once and puts your clipboard back. Password fields and password managers are never read.",
  granted: "Allowed",
  notGranted: "Not allowed",
  grant: "Allow",
  revoke: "Take back",
  modalTitle: (name) => `Allow "${name}" to read selected text`,
  riskWarning: "What you select may include private chats or documents. Every read is recorded and you can take this back anytime.",
  confirm: "Allow",
  cancel: "Cancel",
  auditHeading: "Recent reads",
  sources: {
    accessibility: "read directly",
    clipboard: "read by copying",
  },
  outcomes: {
    succeeded: "Read",
    empty: "Nothing selected",
    denied: "Blocked (not allowed)",
    rateLimited: "Blocked (too frequent)",
    blocked: "Skipped (sensitive window)",
    failed: "Failed",
  },
};
