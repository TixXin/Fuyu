export const zh = {
  tabSessions: "会话",
  tabApprovals: "审批",
  tabTodos: "待办",
  tabSettings: "设置",
  sessionsEmpty: "还没有配对电脑。在电脑上打开浮屿的「手机远控」，扫码配对后这里会列出各家 AI 的会话。",
  approvalsEmpty: "没有等你处理的审批。",
  todosEmpty: "配对电脑后，这里和岛上的待办实时同步。",
  settingsAbout: "关于",
  settingsVersion: "版本",
  selfCheckTitle: "加密自检",
  selfCheckRun: "运行自检",
  selfCheckRunning: "正在自检…",
  selfCheckPassed: "通过，用时 {ms} 毫秒",
  selfCheckFailed: "失败：{error}",
  featureSubtle: "WebCrypto",
  featureUrl: "URL",
  featureTextDecoder: "TextDecoder",
  featureYes: "可用",
  featureNo: "缺失",
};

export type TextKey = keyof typeof zh;
