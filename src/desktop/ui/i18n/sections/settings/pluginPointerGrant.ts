export type PluginPointerGrantText = {
  heading: string;
  granted: string;
  notGranted: string;
  grant: string;
  revoke: string;
  revokeAll: string;
  activeBadge: string;
  modalTitle: (name: string, scope: string) => string;
  riskWarning: string;
  confirm: string;
  cancel: string;
  auditHeading: string;
  outcomes: {
    succeeded: string;
    denied: string;
    revoked: string;
  };
  scopes: {
    region: { title: string; description: string };
    global: { title: string; description: string };
  };
};

export const zhPointerGrant: PluginPointerGrantText = {
  heading: "看鼠标位置",
  granted: "已允许",
  notGranted: "未允许",
  grant: "允许",
  revoke: "收回",
  revokeAll: "全部收回",
  activeBadge: "正在看",
  modalTitle: (name, scope) => `允许「${name}」${scope}`,
  riskWarning: "允许后，它能知道鼠标在屏幕上的位置，看不到你打的字。锁屏、用密码管理器时自动暂停；它在看的时候岛上会一直提示，随时可以收回。",
  confirm: "确认允许",
  cancel: "取消",
  auditHeading: "最近的记录",
  outcomes: {
    succeeded: "已生效",
    denied: "没允许，已拦下",
    revoked: "已收回",
  },
  scopes: {
    region: {
      title: "知道鼠标停在指定的位置",
      description: "只在鼠标进入或离开它划定的几块地方时收到通知，用来做「停上去就弹出来」。别处的鼠标位置它不知道。",
    },
    global: {
      title: "一直知道鼠标的位置",
      description: "知道鼠标在整个屏幕上的位置，看不到你打的字。锁屏、用密码管理器、打开系统授权窗口或设置时自动暂停。",
    },
  },
};

export const enPointerGrant: PluginPointerGrantText = {
  heading: "See the mouse position",
  granted: "Allowed",
  notGranted: "Not allowed",
  grant: "Allow",
  revoke: "Take back",
  revokeAll: "Take back all",
  activeBadge: "Active",
  modalTitle: (name, scope) => `Allow "${name}": ${scope}`,
  riskWarning: "Once allowed, it knows where the mouse is on the screen, never what you type. It pauses on the lock screen and in password managers; the island shows when it is watching, and you can take it back anytime.",
  confirm: "Allow",
  cancel: "Cancel",
  auditHeading: "Recent activity",
  outcomes: {
    succeeded: "Active",
    denied: "Blocked (not allowed)",
    revoked: "Taken back",
  },
  scopes: {
    region: {
      title: "Know when the mouse is on certain spots",
      description: "It is told only when the mouse enters or leaves a few spots it marks, to show something on hover. It does not know where the mouse is elsewhere.",
    },
    global: {
      title: "Always know where the mouse is",
      description: "Knows the mouse position anywhere on the screen, never what you type. Pauses on the lock screen, in password managers, system prompts and Settings.",
    },
  },
};
