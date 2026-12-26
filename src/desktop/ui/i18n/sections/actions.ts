export type ActionsText = {
  page: string;
  run: string;
  cancel: string;
  close: string;
  running: (title: string) => string;
  step: (step: number) => string;
  params: { title: (title: string) => string; submit: string; badNumber: string; on: string };
  secrets: { title: (title: string) => string; hint: string; placeholder: (name: string) => string; submit: string; failed: string };
  confirm: {
    first: (title: string) => string;
    changed: (title: string) => string;
    command: (title: string) => string;
    typing: (title: string) => string;
    madeBy: (plugin: string) => string;
    changedBy: (plugin: string) => string;
    risk: { medium: string; high: string; typing: string };
    willDo: string;
    commands: string;
    typed: string;
    always: string;
    allow: string;
  };
  result: { copy: string; paste: string; todo: string; copied: string; added: string; failed: string; open: string; done: (title: string) => string };
  error: {
    title: (title: string) => string;
    unnamed: string;
    at: (step: number, type: string) => string;
    before: string;
    codes: Record<string, string>;
    pluginMissing: (plugin: string) => string;
    aiSettings: string;
    plugins: string;
  };
  list: { title: string; empty: string; dock: string; undock: string; dockFull: (max: number) => string; widget: string; unwidget: string; count: (used: number, max: number) => string };
  widget: { empty: string; pick: string; manage: string };
};

export const zhCN: ActionsText = {
  page: "动作",
  run: "运行",
  cancel: "取消",
  close: "关闭",
  running: (title) => `正在运行「${title}」`,
  step: (step) => `第 ${step} 步`,
  params: { title: (title) => `运行「${title}」前填几项`, submit: "运行", badNumber: "这里要填数字", on: "开" },
  secrets: { title: (title) => `「${title}」还差密钥`, hint: "存进系统凭据，只给这个动作用，不跟着同步", placeholder: (name) => `填 ${name}`, submit: "保存并运行", failed: "没存上，再试一次" },
  confirm: {
    first: (title) => `第一次运行「${title}」`,
    changed: (title) => `「${title}」的内容变了，再确认一次`,
    command: (title) => `「${title}」要在你的电脑上运行命令`,
    typing: (title) => `「${title}」要往当前窗口输入文字`,
    madeBy: (plugin) => `这个动作是「${plugin}」建的`,
    changedBy: (plugin) => `内容被「${plugin}」改过`,
    risk: { medium: "要联网或用 AI", high: "会运行命令", typing: "会往当前窗口输入" },
    willDo: "它会做什么",
    commands: "这次要运行",
    typed: "这次要输入",
    always: "以后不再问",
    allow: "运行",
  },
  result: { copy: "复制", paste: "粘贴到前台应用", todo: "加为待办", copied: "已复制", added: "已加为待办", failed: "没做成", open: "看完整结果", done: (title) => `「${title}」完成了` },
  error: {
    title: (title) => `「${title}」没跑完`,
    unnamed: "这个动作",
    at: (step, type) => `第 ${step} 步（${type}）`,
    before: "还没开始",
    codes: {
      timeout: "超时了",
      canceled: "已取消",
      "no-input": "这个动作要文字，但没拿到",
      "no-match": "没找到要的内容",
      "ai-not-set": "还没设置 AI",
      "http-status": "网站返回了错误",
      network: "连不上网络",
      redirect: "网站跳到了别的域名，已拦下",
      "too-large": "内容太大",
      "bad-input": "输入不对",
      exit: "命令出错退出",
      unavailable: "这台电脑上用不了",
      "not-found": "动作已经删了",
      "turned-off": "已停用，后面的步骤没有运行",
      "no-folder": "工作目录不存在，或者打不开",
      "input-lost": "这次的内容不是文字，岛上没法再带一次，请回到原来的地方重新运行",
      "state-unreadable": "暂时读不到动作的确认和设置，过一分钟再试",
    },
    pluginMissing: (plugin) => `要用的插件 ${plugin} 没装或没开`,
    aiSettings: "去设置 AI",
    plugins: "去看插件",
  },
  list: {
    title: "能放到岛上的动作",
    empty: "还没有能放到岛上的动作：不要文字的动作，或出现位置里有「岛上按钮」的动作才能放。",
    dock: "放到侧边翼",
    undock: "从侧边翼拿下",
    dockFull: (max) => `侧边翼最多放 ${max} 个动作`,
    widget: "放进面板组件",
    unwidget: "从面板组件拿下",
    count: (used, max) => `侧边翼 ${used}/${max}`,
  },
  widget: { empty: "还没选动作", pick: "选动作", manage: "管理动作" },
};

export const en: ActionsText = {
  page: "Actions",
  run: "Run",
  cancel: "Cancel",
  close: "Close",
  running: (title) => `Running "${title}"`,
  step: (step) => `Step ${step}`,
  params: { title: (title) => `Fill in before running "${title}"`, submit: "Run", badNumber: "Enter a number", on: "On" },
  secrets: { title: (title) => `"${title}" needs a key`, hint: "Kept in the system keychain for this action only, never synced", placeholder: (name) => `Enter ${name}`, submit: "Save and run", failed: "Could not save it, try again" },
  confirm: {
    first: (title) => `Run "${title}" for the first time`,
    changed: (title) => `"${title}" has changed, please confirm again`,
    command: (title) => `"${title}" runs a command on this computer`,
    typing: (title) => `"${title}" types into the active window`,
    madeBy: (plugin) => `Made by ${plugin}`,
    changedBy: (plugin) => `Changed by ${plugin}`,
    risk: { medium: "Uses the internet or AI", high: "Runs a command", typing: "Types into the active window" },
    willDo: "What it does",
    commands: "This time it runs",
    typed: "This time it types",
    always: "Don't ask again",
    allow: "Run",
  },
  result: { copy: "Copy", paste: "Paste into the front app", todo: "Add as a to-do", copied: "Copied", added: "Added as a to-do", failed: "That did not work", open: "Show the full result", done: (title) => `"${title}" is done` },
  error: {
    title: (title) => `"${title}" stopped`,
    unnamed: "This action",
    at: (step, type) => `Step ${step} (${type})`,
    before: "Before the first step",
    codes: {
      timeout: "Took too long",
      canceled: "Canceled",
      "no-input": "This action needs text and got none",
      "no-match": "Found nothing to use",
      "ai-not-set": "AI is not set up yet",
      "http-status": "The website answered with an error",
      network: "Could not reach the network",
      redirect: "The website sent it to another domain, so it stopped",
      "too-large": "The content is too large",
      "bad-input": "The input does not fit",
      exit: "The command failed",
      unavailable: "Not available on this computer",
      "not-found": "The action was deleted",
      "turned-off": "Turned off, so the remaining steps did not run",
      "no-folder": "The working folder does not exist or cannot be opened",
      "input-lost": "What it was given is not text, so the island cannot send it again. Run it again from where you started",
      "state-unreadable": "Saved confirmations and settings can't be read right now. Try again in a minute",
    },
    pluginMissing: (plugin) => `The plugin ${plugin} is not installed or is off`,
    aiSettings: "Set up AI",
    plugins: "Open plugins",
  },
  list: {
    title: "Actions for the island",
    empty: "No action can go on the island yet: it needs one that takes no text, or one with Island button in where it shows.",
    dock: "Put on the side dock",
    undock: "Take off the side dock",
    dockFull: (max) => `The side dock holds up to ${max} actions`,
    widget: "Put in the panel widget",
    unwidget: "Take out of the panel widget",
    count: (used, max) => `Side dock ${used}/${max}`,
  },
  widget: { empty: "No actions picked yet", pick: "Pick actions", manage: "Manage actions" },
};
