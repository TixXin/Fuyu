export type PluginGrantPromptText = {
  title: (name: string) => string;
  intro: string;
  approvalsTitle: string;
  approvalsDescription: string;
  inDetails: string;
  marketWarning: string;
  allow: string;
  later: string;
  openDetails: string;
  restarting: string;
  allowAll: string;
  bulk: {
    banner: (count: number) => string;
    bannerBody: string;
    open: string;
    title: string;
    intro: string;
    choose: (name: string) => string;
    confirm: (count: number) => string;
    restarting: string;
    failed: (name: string, reason: string) => string;
  };
};

export const zhGrantPrompt: PluginGrantPromptText = {
  title: (name) => `「${name}」需要你允许`,
  intro: "这个插件要用到下面这些能力，你同意后才能用。不同意也能装着，以后在插件详情里随时允许或收回。",
  approvalsTitle: "处理 Agent 审批",
  approvalsDescription: "替你拒绝或放行 AI Agent 的操作。放行到什么程度，要到插件详情里选。",
  inDetails: "在详情里允许",
  marketWarning: "市场对这个插件发出了提醒，想清楚再允许",
  allow: "允许",
  later: "以后再说",
  openDetails: "去插件详情",
  restarting: "已允许，正在重启插件…",
  allowAll: "全部允许",
  bulk: {
    banner: (count) => `${count} 个插件还有能力等你允许`,
    bannerBody: "没允许前，这部分功能用不了。可以一次全部允许，也可以只挑几个。",
    open: "一键允许…",
    title: "一次允许多个插件",
    intro: "勾选的插件会得到它下面列出的全部能力。以后可以在插件详情里逐项收回。",
    choose: (name) => `允许「${name}」`,
    confirm: (count) => `允许这 ${count} 个插件`,
    restarting: "正在允许，需要时会重启插件…",
    failed: (name, reason) => `「${name}」没能允许：${reason}`,
  },
};

export const enGrantPrompt: PluginGrantPromptText = {
  title: (name) => `"${name}" needs your permission`,
  intro: "This plugin uses the abilities below, which only work once you allow them. You can keep it installed without allowing them, and allow them or take them back later in the plugin's details.",
  approvalsTitle: "Handle agent approvals",
  approvalsDescription: "Denies or allows AI agent actions for you. Pick how much it may allow in the plugin's details.",
  inDetails: "Allowed in details",
  marketWarning: "The market flagged this plugin; think twice before allowing it",
  allow: "Allow",
  later: "Not now",
  openDetails: "Open plugin details",
  restarting: "Allowed, restarting the plugin…",
  allowAll: "Allow all",
  bulk: {
    banner: (count) => `${count} plugins are waiting for you to allow some abilities`,
    bannerBody: "Those parts won't work until you do. Allow them all at once, or pick a few.",
    open: "Allow all…",
    title: "Allow several plugins at once",
    intro: "Each ticked plugin gets every ability listed under it. You can take them back one by one in the plugin's details.",
    choose: (name) => `Allow "${name}"`,
    confirm: (count) => (count === 1 ? "Allow 1 plugin" : `Allow ${count} plugins`),
    restarting: "Allowing, and restarting plugins that need it…",
    failed: (name, reason) => `"${name}" could not be allowed: ${reason}`,
  },
};
