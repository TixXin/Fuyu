export type SettingsLocalApiText = {
  title: string;
  hint: string;
  heroHint: string;
  statusRunning: string;
  statusOff: string;
  statusError: string;
  localOnlyBadge: string;
  tokenProtectedBadge: string;
  connectionTitle: string;
  connectionHint: string;
  addressOff: string;
  allowWrite: string;
  allowWriteHint: string;
  allowNotify: string;
  allowNotifyHint: string;
  allowActivities: string;
  allowActivitiesHint: string;
  address: string;
  configFile: string;
  token: string;
  tokenHint: string;
  copy: string;
  copied: string;
  resetToken: string;
  resetTokenAction: string;
  resetTokenConfirm: string;
  resetTokenHint: string;
  resetTokenCopyOutdated: (path: string) => string;
  notRunning: string;
  accessTitle: string;
  capabilitiesTitle: string;
  accessHint: string;
  todos: string;
  agents: string;
  clipboard: string;
  notices: string;
  canNotify: string;
  needsNotify: string;
  activities: string;
  canShowActivities: string;
  needsActivities: string;
  canReadWrite: string;
  canRead: string;
  canReport: string;
  needsWrite: string;
  featureOff: string;
  featureOffNote: string;
  clipboardBadge: string;
  clipboardGrant: string;
  openPage: string;
  tryTitle: string;
  tryHint: string;
  tryNotifyHint: string;
  tryActivityHint: string;
  tryOffHint: string;
  shellMac: string;
  shellWin: string;
  sendersTitle: string;
  sendersHint: string;
  pluginToolsTitle: string;
  pluginToolsHint: string;
  pluginToolOfficial: string;
  pluginToolThirdParty: string;
  pluginToolSchema: (length: number) => string;
  senderOn: string;
  senderMuted: string;
  docs: string;
  mcp: SettingsLocalApiMcpText;
};

export type SettingsLocalApiMcpText = {
  title: string;
  hint: string;
  command: string;
  commandHint: string;
  commandMissing: string;
  installed: string;
  other: string;
  missing: string;
  notDetected: string;
  add: string;
  update: string;
  remove: string;
  working: string;
};

export const zhCN: SettingsLocalApiText = {
  title: "本机接口",
  hint: "让脚本和其他程序经 HTTP 读写待办和每日笔记、上报 AI Agent 状态、在岛上弹消息。只接受本机请求，要带访问令牌。关闭后地址立即停止监听。",
  heroHint: "让脚本和本地程序经 HTTP 读写待办与笔记、上报 Agent 状态或在岛上弹消息。",
  statusRunning: "运行中",
  statusOff: "已关闭",
  statusError: "异常",
  localOnlyBadge: "仅限本机 127.0.0.1",
  tokenProtectedBadge: "需要令牌",
  connectionTitle: "连接与凭据",
  connectionHint: "只有这台电脑上的程序能用，而且要带上访问令牌。关掉开关后马上停用。",
  addressOff: "开启本机接口后自动分配本机监听地址",
  allowWrite: "允许修改待办、笔记和 Agent 状态",
  allowWriteHint: "关闭时只能读取，写请求回 403。",
  allowNotify: "允许弹消息",
  allowNotifyHint: "打开后脚本和其他程序能在岛上弹一条消息。和「允许修改」分开，关闭时回 403。",
  allowActivities: "允许实时活动",
  allowActivitiesHint: "打开后脚本和其他程序能把正在进行的事（下载、编译、CI）放到岛上，带进度和按钮，你点的按钮会传回给它。关闭时回 403，岛上已有的活动一并清掉。",
  address: "地址",
  configFile: "配置文件",
  token: "访问令牌",
  tokenHint: "令牌不在这里显示，复制后粘贴到脚本里。",
  copy: "复制",
  copied: "已复制",
  resetToken: "重新生成令牌",
  resetTokenAction: "重新生成",
  resetTokenConfirm: "确认换新",
  resetTokenHint: "换新后旧令牌立即失效。脚本里直接写了令牌的，要换成新的；从 local-api.json 读令牌的脚本和 MCP 不用改。",
  resetTokenCopyOutdated: (path) => `令牌已换新，但给旧工具读的副本没写成，里面还是旧令牌：${path}。确认这个文件能写入，再重新生成一次。`,
  notRunning: "没有在运行",
  accessTitle: "权限",
  capabilitiesTitle: "开放的能力",
  accessHint: "只开放这里列出的几样。邮件、聊天消息、凭据和截图不对本机接口开放。",
  todos: "待办和每日笔记",
  agents: "AI Agent 状态灯",
  clipboard: "剪贴板历史",
  notices: "弹消息",
  canNotify: "可以弹消息",
  needsNotify: "要先打开「允许弹消息」",
  activities: "实时活动",
  canShowActivities: "可以显示活动",
  needsActivities: "要先打开「允许实时活动」",
  canReadWrite: "可读写",
  canRead: "只读",
  canReport: "可上报",
  needsWrite: "要先打开「允许修改」",
  featureOff: "功能已关闭",
  featureOffNote: "该功能关着，请求回 503",
  clipboardBadge: "只读 · 独立开关",
  clipboardGrant: "需在剪贴板设置里打开「允许本地接口读取历史」",
  openPage: "去设置",
  tryTitle: "试一下",
  tryHint: "在终端里运行，会返回浮屿的版本号。令牌从配置文件里读，不用写进脚本。",
  tryNotifyHint: "在终端里运行，岛上会弹出一条消息。令牌从配置文件里读，不用写进脚本。",
  tryActivityHint: "在终端里运行，岛上会出现一项带进度和「OK」按钮的活动，第二行一直等到你在岛上点了按钮。令牌从配置文件里读，不用写进脚本。",
  tryOffHint: "开启本机接口后即可复制并在终端里运行，令牌自动从配置文件读取。",
  shellMac: "终端 · curl",
  shellWin: "PowerShell",
  sendersTitle: "消息来源",
  pluginToolsTitle: "插件提供的工具",
  pluginToolsHint: "正在运行的插件通过 MCP 给 AI 代理提供的工具，关掉的代理就看不到、也调不了。官方插件的默认打开，其他插件的默认关着，信得过再打开：工具的名字和说明由插件作者写，代理会照着读。代理一般在启动时读取工具列表，改动后重开代理才生效。",
  pluginToolOfficial: "官方插件。",
  pluginToolThirdParty: "第三方插件。",
  pluginToolSchema: (length) => `参数说明另有 ${length} 字，代理也会读到。`,
  sendersHint: "弹过消息的来源都列在这里。关掉的来源照常回 200，只是不弹出。每个来源每分钟最多 10 条，同时最多 16 个来源。",
  senderOn: "照常弹出",
  senderMuted: "已静音，发来的消息不弹出",
  docs: "全部接口说明",
  mcp: {
    title: "给 AI 工具用（MCP）",
    hint: "把浮屿写进 AI 代理的 MCP 配置，代理就能在岛上弹消息、加待办、往今天的笔记追加一行、读剪贴板里的文字。能不能做仍看上面的开关，没打开的会告诉代理该开哪一个。改完重开那个代理生效；只改名为 fuyu 的那一条，改前把原文件备份成 .fuyu-backup。",
    command: "fuyu 命令",
    commandHint: "其他支持 MCP 的工具，命令填这个路径，参数填 mcp。",
    commandMissing: "这份浮屿旁边没有 fuyu 命令，装上安装包里的浮屿后才能配置。",
    installed: "已配置",
    other: "已有一条 fuyu，但指向别处（例如旧的 npx fuyu-plugin），点「更新」改成这里的",
    missing: "还没配置",
    notDetected: "没在这台电脑上找到它，配置后它装好就能用",
    add: "添加",
    update: "更新",
    remove: "移除",
    working: "正在写入…",
  },
};

export const en: SettingsLocalApiText = {
  title: "Local API",
  hint: "Lets scripts and other programs read and change todos and the daily note, report AI agent status and pop messages on the island over HTTP. Only accepts requests from this computer, with an access token. Turning it off stops listening right away.",
  heroHint: "Lets local scripts and tools read or update todos and notes, report agent status, or pop messages on the island over HTTP.",
  statusRunning: "Running",
  statusOff: "Off",
  statusError: "Error",
  localOnlyBadge: "Local only · 127.0.0.1",
  tokenProtectedBadge: "Token required",
  connectionTitle: "Connection & credentials",
  connectionHint: "Only accepts loopback requests from this computer, with an access token. Switching Local API off stops listening immediately.",
  addressOff: "Assigned when Local API is turned on",
  allowWrite: "Allow changes to todos, notes and agent status",
  allowWriteHint: "When off, it can only read; writes answer 403.",
  allowNotify: "Allow messages",
  allowNotifyHint: "Lets scripts and other programs pop a message on the island. Separate from “Allow changes”; when off, it answers 403.",
  allowActivities: "Allow live activities",
  allowActivitiesHint: "Lets scripts and other programs put ongoing work (downloads, builds, CI) on the island with progress and buttons; the button you press is sent back. When off, it answers 403 and clears the activities on the island.",
  address: "Address",
  configFile: "Config file",
  token: "Access token",
  tokenHint: "The token is not shown here; copy it and paste it into your script.",
  copy: "Copy",
  copied: "Copied",
  resetToken: "Regenerate token",
  resetTokenAction: "Regenerate",
  resetTokenConfirm: "Confirm regenerate",
  resetTokenHint: "The old token stops working at once. Update scripts that have the token written in them; scripts and MCP clients that read local-api.json need no change.",
  resetTokenCopyOutdated: (path) => `The token was replaced, but the copy older tools read could not be saved and still has the old one: ${path}. Make sure that file can be written, then regenerate again.`,
  notRunning: "Not running",
  accessTitle: "Access",
  capabilitiesTitle: "Available routes",
  accessHint: "Only what is listed here is open. Mail, chat messages, credentials and screenshots are not available through the local API.",
  todos: "Todos and the daily note",
  agents: "AI agent status light",
  clipboard: "Clipboard history",
  notices: "Messages",
  canNotify: "Can pop messages",
  needsNotify: "Needs “Allow messages”",
  activities: "Live activities",
  canShowActivities: "Can show activities",
  needsActivities: "Needs “Allow live activities”",
  canReadWrite: "Read & write",
  canRead: "Read only",
  canReport: "Can report",
  needsWrite: "Needs “Allow changes”",
  featureOff: "Feature off",
  featureOffNote: "This feature is off; requests answer 503",
  clipboardBadge: "Read only · Separate switch",
  clipboardGrant: "Turn on “Let the local API read the history” in clipboard settings",
  openPage: "Open settings",
  tryTitle: "Try it",
  tryHint: "Run it in a terminal; it returns Fuyu's version. The token is read from the config file, so it never goes into your script.",
  tryNotifyHint: "Run it in a terminal; a message pops up on the island. The token is read from the config file, so it never goes into your script.",
  tryActivityHint: "Run it in a terminal; an activity with progress and an “OK” button appears on the island, and the second line waits until you press it. The token is read from the config file, so it never goes into your script.",
  tryOffHint: "Turn Local API on to copy and run this snippet in a terminal. The token is read from the config file.",
  shellMac: "Terminal · curl",
  shellWin: "PowerShell",
  sendersTitle: "Message sources",
  pluginToolsTitle: "Tools from plugins",
  pluginToolsHint: "Tools that running plugins offer to AI agents through MCP. Agents cannot see or call a tool that is off. Tools of official plugins start on; tools of other plugins start off, so turn on the ones you trust: agents read the names and descriptions their authors wrote. Agents usually read the list when they start, so restart the agent after a change.",
  pluginToolOfficial: "Official plugin.",
  pluginToolThirdParty: "Third-party plugin.",
  pluginToolSchema: (length) => `Its arguments are described in another ${length} characters, which agents read too.`,
  sendersHint: "Every source that has sent a message is listed here. A source that is off still gets 200, its messages just do not pop up. At most 10 messages a minute per source, and 16 sources at a time.",
  senderOn: "Pops up as usual",
  senderMuted: "Muted; its messages do not pop up",
  docs: "All routes",
  mcp: {
    title: "For AI tools (MCP)",
    hint: "Add Fuyu to an AI agent's MCP settings and the agent can show messages on the island, add todos, append a line to today's note and read text from the clipboard. The switches above still decide what is allowed; when one is off, the agent is told which one to turn on. Restart the agent after changing this. Only the entry named fuyu is changed, and the file is backed up as .fuyu-backup first.",
    command: "fuyu command",
    commandHint: "For other tools that support MCP, use this path as the command and mcp as the argument.",
    commandMissing: "This copy of Fuyu has no fuyu command next to it; install Fuyu with its installer to set this up.",
    installed: "Set up",
    other: "Has a fuyu entry that points elsewhere (for example the old npx fuyu-plugin); Update points it here",
    missing: "Not set up",
    notDetected: "Not found on this computer; once it is installed it will pick this up",
    add: "Add",
    update: "Update",
    remove: "Remove",
    working: "Writing…",
  },
};
