export type PluginGrantPromptText = {
  title: (name: string) => string;
  intro: string;
  approvalsTitle: string;
  approvalsDescription: string;
  inDetails: string;
  allow: string;
  later: string;
  openDetails: string;
  restarting: string;
};

export const zhGrantPrompt: PluginGrantPromptText = {
  title: (name) => `「${name}」需要你授权`,
  intro: "这个插件要用到下面这些能力，你同意后才能用。不同意也能装着，以后在插件详情里随时授权或撤销。",
  approvalsTitle: "处理 Agent 审批",
  approvalsDescription: "替你拒绝或放行 AI Agent 的操作。要选放行范围，请到插件详情里授权。",
  inDetails: "在详情里授权",
  allow: "允许",
  later: "以后再说",
  openDetails: "去插件详情",
  restarting: "已授权，正在重启插件…",
};

export const enGrantPrompt: PluginGrantPromptText = {
  title: (name) => `"${name}" needs your permission`,
  intro: "This plugin uses the abilities below, which only work once you allow them. You can keep it installed without allowing them, and grant or revoke them later in the plugin's details.",
  approvalsTitle: "Handle agent approvals",
  approvalsDescription: "Denies or allows AI agent actions for you. Pick how much it may allow in the plugin's details.",
  inDetails: "Granted in details",
  allow: "Allow",
  later: "Not now",
  openDetails: "Open plugin details",
  restarting: "Allowed, restarting the plugin…",
};
