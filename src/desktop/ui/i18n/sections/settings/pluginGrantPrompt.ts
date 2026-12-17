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
  phone: PluginGrantPhoneText;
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

export type PluginGrantPhoneText = {
  intro: string;
  warning: string;
  allow: (count: number) => string;
  chooseOne: string;
  choose: (title: string) => string;
  items: Record<"approvals" | "computer" | "power" | "audio" | "display", { title: string; description: string }>;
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
  phone: {
    intro: "手机遥控要你点这一次，下面的事才能在手机上做。每一项都能单独取消勾选，取消的以后可以在插件详情里再开。",
    warning: "勾上「批准」或「点击、输入」，就等于让这部手机替你操作这台电脑。不勾这两项，手机照样能看屏幕、粘贴到光标处（可以带回车）、运行动作、把 Claude 窗口拉到前面代为输入；这些要关，请到手机面板设置和手机远控设置里关。只在你信任这部手机时允许。",
    allow: (count) => `允许选中的 ${count} 项`,
    chooseOne: "至少勾选一项才能允许",
    choose: (title) => `允许：${title}`,
    items: {
      approvals: { title: "手机可以批准 AI 代理的操作", description: "AI 代理要运行命令、改文件时，你可以在手机上放行或拒绝，也能选「本次会话都允许」，之后同类操作不再逐个问你。拿到这一档后，手机发消息时还可以让代理不经逐条批准直接改文件。" },
      computer: { title: "手机可以替你点击、输入", description: "手机能点电脑上的按钮、输入文字。看窗口和截图不靠这一项，手机面板的「桌面视图」开着就能看，不想让手机看就在电脑设置的手机面板里关掉它。只有 Mac 上，还要在系统设置里另外允许辅助功能和屏幕录制。" },
      power: { title: "手机连着时电脑不休眠", description: "手机连着期间，电脑不会自动睡眠，会多耗一些电。" },
      audio: { title: "手机可以调音量和声音输出", description: "在手机上调电脑的音量、静音，切换声音输出设备。" },
      display: { title: "手机可以调屏幕亮度", description: "在手机上调电脑屏幕的亮度。" },
    },
  },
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
  phone: {
    intro: "Phone remote needs this one go-ahead before the things below work from your phone. You can untick any item; ticked-off ones can be turned on later in the plugin's details.",
    warning: "Ticking \"approve\" or \"click and type\" lets this phone operate your computer for you. Without these two the phone can still see the screen, paste at the cursor (with Enter), run actions and bring a Claude window forward to type into it; to turn those off, use the phone panel settings and the phone remote settings. Only allow it for a phone you trust.",
    allow: (count) => (count === 1 ? "Allow 1 selected item" : `Allow ${count} selected items`),
    chooseOne: "Tick at least one item to allow it",
    choose: (title) => `Allow: ${title}`,
    items: {
      approvals: { title: "Phone can approve AI agent actions", description: "When an AI agent wants to run a command or edit files, you can allow or deny it from your phone, or pick \"allow for this session\" so similar actions stop asking one by one. With this level, a message sent from the phone can also have the agent edit files without asking for each one." },
      computer: { title: "Phone can click and type for you", description: "The phone can click buttons and type text on your computer. Seeing windows and screenshots does not depend on this: it works whenever the phone panel's Desktop view is on, and you can turn that off in the phone panel settings on your computer. On a Mac only, Accessibility and Screen Recording must also be allowed in system settings." },
      power: { title: "Computer stays awake while the phone is connected", description: "While the phone is connected, the computer won't sleep on its own, which uses a little more power." },
      audio: { title: "Phone can change volume and sound output", description: "Change the computer's volume, mute it, or switch the sound output from your phone." },
      display: { title: "Phone can change screen brightness", description: "Change the computer screen's brightness from your phone." },
    },
  },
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
