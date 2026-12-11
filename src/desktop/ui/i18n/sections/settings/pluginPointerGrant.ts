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
  auditEmpty: string;
  islandActive: (names: string) => string;
  islandStopAria: string;
  islandOpenSettingsAria: string;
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
  heading: "鼠标监听权限",
  granted: "已授权",
  notGranted: "未授权",
  grant: "授权",
  revoke: "撤销",
  revokeAll: "全部撤销",
  activeBadge: "监听中",
  modalTitle: (name, scope) => `授予「${name}」${scope}权限`,
  riskWarning: "风险提示：授权后该插件宿主可按需监听屏幕鼠标位置（绝不含键盘内容，锁屏与密码管理器/系统授权窗自动暂停）。监听期间悬浮岛会常驻提示，可随时一键急停撤销。",
  confirm: "确认授权",
  cancel: "取消",
  auditHeading: "最近鼠标监听记录",
  auditEmpty: "本次运行暂无鼠标监听授权或拦截记录。",
  islandActive: (names) => `插件正在监听鼠标：${names}`,
  islandStopAria: "停止并撤销该插件鼠标监听权限",
  islandOpenSettingsAria: "打开插件权限设置",
  outcomes: {
    succeeded: "已生效",
    denied: "未授权已拦截",
    revoked: "已撤销",
  },
  scopes: {
    region: {
      title: "悬停热区（pointer:region）",
      description: "登记最多 8 个屏幕触发矩形，仅接收进入与离开事件（用于悬停显示附带悬浮窗），不暴露热区外坐标。",
    },
    global: {
      title: "全局鼠标坐标（pointer:global）",
      description: "订阅节流后的全局鼠标坐标（不含键盘输入）；锁屏或切到密码管理器、系统授权窗和设置页时自动静默暂停。",
    },
  },
};

export const enPointerGrant: PluginPointerGrantText = {
  heading: "Pointer monitor permissions",
  granted: "Granted",
  notGranted: "Not granted",
  grant: "Grant",
  revoke: "Revoke",
  revokeAll: "Revoke all",
  activeBadge: "Active",
  modalTitle: (name, scope) => `Grant "${name}" ${scope}`,
  riskWarning: "Risk warning: once granted, this plugin's host can observe pointer coordinates (never keyboard input; automatically paused on lock screen, password managers, OS auth prompts, and Settings). The island shows an active indicator with one-click revoke.",
  confirm: "Confirm grant",
  cancel: "Cancel",
  auditHeading: "Recent pointer monitor activity",
  auditEmpty: "No pointer monitor grant or block events recorded in this session.",
  islandActive: (names) => `Pointer monitored by: ${names}`,
  islandStopAria: "Stop and revoke pointer monitor access",
  islandOpenSettingsAria: "Open plugin permission settings",
  outcomes: {
    succeeded: "Active",
    denied: "Blocked (not granted)",
    revoked: "Revoked",
  },
  scopes: {
    region: {
      title: "Hover regions (pointer:region)",
      description: "Register up to 8 screen trigger rectangles and receive enter/leave events only, without seeing pointer coordinates outside those regions.",
    },
    global: {
      title: "Global pointer coordinates (pointer:global)",
      description: "Subscribe to throttled global cursor coordinates (never keyboard input); automatically paused on lock screen, password managers, OS auth prompts, and Settings.",
    },
  },
};
