type StepKey = "transform" | "show" | "copy" | "paste" | "openUrl" | "todo" | "note" | "http" | "ai" | "command" | "run" | "branch" | "service" | "intent";
type Risk = "none" | "low" | "medium" | "high";
type Surface = "clipboard" | "selection" | "search" | "island" | "hotkey";
type Template = "blank" | "search" | "format" | "ai" | "command";

export type SettingsActionsText = {
  title: string;
  hint: string;
  newTitle: string;
  templates: Record<Template, { title: string; hint: string }>;
  samplesTitle: string;
  samplesHint: string;
  mineTitle: string;
  marketTitle: string;
  brokenTitle: string;
  brokenHint: string;
  empty: string;
  loadFailed: (reason: string) => string;
  hostOff: string;
  stateUnreadable: string;
  risk: Record<Risk, string>;
  surfaces: Record<Surface, string>;
  surfacesAuto: string;
  readOnly: string;
  unavailable: string;
  missingSecrets: (names: string) => string;
  enable: (title: string) => string;
  shortcut: string;
  shortcutNone: string;
  shortcutPress: string;
  shortcutClear: string;
  shortcutNeedsSurface: string;
  run: string;
  edit: string;
  view: string;
  share: {
    importFile: string;
    importHint: string;
    dropHere: string;
    importedTitle: string;
    imported: (title: string) => string;
    unreviewed: string;
    unreviewedHint: string;
    exportFile: string;
    exportedFile: string;
    copyLink: string;
    linkCopied: string;
    linkTooLong: string;
    dialogTitle: string;
    fromFile: (name: string) => string;
    fromLink: string;
    warning: string;
    replaces: (title: string) => string;
    readOnlyNote: string;
    invalidTitle: string;
    cancel: string;
    confirm: string;
    importing: string;
    marketTitle: string;
    marketBody: (id: string) => string;
    gotIt: string;
  };
  remove: string;
  removeConfirm: string;
  removeHint: string;
  back: string;
  discard: string;
  unsaved: string;
  save: string;
  saving: string;
  saved: string;
  saveFirst: string;
  saveFailed: (reason: string) => string;
  copyToEdit: string;
  copySuffix: string;
  readOnlyHint: string;
  modeForm: string;
  modeJson: string;
  basicsTitle: string;
  fieldTitle: string;
  fieldDescription: string;
  fieldInput: string;
  inputText: string;
  inputNone: string;
  fieldMatch: string;
  matchAny: string;
  match: Record<"url" | "email" | "number" | "path" | "json" | "timestamp" | "regex", string>;
  fieldRegex: string;
  fieldSurfaces: string;
  fieldKeyword: string;
  fieldKeywordHint: string;
  stepsTitle: string;
  addStep: string;
  steps: Record<StepKey, string>;
  stepNumber: (n: number) => string;
  stepName: string;
  stepNameHint: string;
  moveUp: string;
  moveDown: string;
  drag: string;
  removeStep: string;
  insertVariable: string;
  variables: { input: string; prev: string; today: string; now: string; param: (name: string) => string; step: (n: number, name: string | null) => string };
  fields: {
    text: string;
    op: string;
    pattern: string;
    replacement: string;
    ignoreCase: string;
    group: string;
    path: string;
    unit: string;
    showActions: string;
    showAction: Record<"copy" | "paste" | "todo", string>;
    enter: string;
    url: string;
    site: string;
    siteCustom: string;
    todoTitle: string;
    todoDate: string;
    todoProject: string;
    todoNote: string;
    append: string;
    method: string;
    headers: string;
    headersHint: string;
    body: string;
    pick: string;
    timeout: string;
    aiMode: string;
    aiPrompt: string;
    aiCustom: string;
    plugin: string;
    command: string;
    args: string;
    argsJsonHint: string;
    program: string;
    runArgs: string;
    runArgsHint: string;
    cwd: string;
    stdin: string;
  };
  ops: Record<string, string>;
  aiTasks: Record<"summarize" | "polish" | "grammar" | "translate", string>;
  summaryTitle: string;
  summaryRisk: (risk: string) => string;
  summaryDomains: (domains: string) => string;
  summaryProblems: (n: number) => string;
  summaryStepProblems: string;
  summaryWarnings: string;
  jsonHint: string;
  jsonInvalid: (reason: string) => string;
  trialTitle: string;
  trialHint: string;
  trialInput: string;
  trialRun: string;
  trialCancel: string;
  trialRunning: (step: number) => string;
  trialDone: string;
  trialFailed: (step: number, type: string, message: string) => string;
  trialCanceled: string;
  trialNoOutput: string;
  trialShown: string;
  trialAiLocal: string;
  trialAiCloud: string;
  trialParams: string;
  trialSecrets: string;
  trialConfirm: string;
  trialConfirmCommand: string;
  trialAlways: string;
  trialContinue: string;
  secretsTitle: string;
  secretsHint: string;
  secretSet: string;
  secretMissing: string;
  secretSave: string;
  secretRemove: string;
  secretPlaceholder: string;
  schedule: {
    title: string;
    hint: string;
    empty: string;
    unreadable: string;
    needActionHint: string;
    add: string;
    editTitle: string;
    newTitle: string;
    actionLabel: string;
    inputLabel: string;
    inputPlaceholder: string;
    kindLabel: string;
    kinds: Record<"once" | "interval" | "daily" | "cron", string>;
    onceLabel: string;
    intervalLabel: string;
    intervalUnit: string;
    intervalEvery: (minutes: number) => string;
    dailyTimeLabel: string;
    weekdaysLabel: string;
    weekdaysHint: string;
    weekdays: readonly string[];
    everyDay: string;
    cronLabel: string;
    cronPlaceholder: string;
    cronPresets: { hourly: string; weekdayMorning: string; dailyEvening: string };
    previewTitle: string;
    previewEmpty: string;
    catchUpLabel: string;
    catchUpHint: string;
    catchUpTag: string;
    missed: string;
    notifyFailureLabel: string;
    notifyFailureHint: string;
    nextRun: (time: string) => string;
    lastRun: (status: string, time: string) => string;
    lastRunCatchUp: string;
    states: Record<"done" | "failed" | "canceled" | "blocked", string>;
    actionUnavailable: string;
    runNow: string;
    running: string;
    edit: string;
    remove: string;
    removeConfirm: string;
    save: string;
    cancel: string;
    enable: (title: string) => string;
    summaryOnce: (time: string) => string;
    summaryDaily: (days: string, time: string) => string;
    summaryCron: (expr: string) => string;
  };
};

export const zhCN: SettingsActionsText = {
  title: "动作",
  hint: "不用写代码，把几步操作串起来：搜一下、改个格式、问 AI、跑一条命令。动作出现在剪贴板 Ctrl+K、划词和快捷键里。",
  newTitle: "新建动作",
  templates: {
    search: { title: "用某个网站搜", hint: "选中的文字放进网址，在浏览器里打开" },
    format: { title: "改格式后复制", hint: "整理一下文字，再放回剪贴板" },
    ai: { title: "问 AI", hint: "让 AI 总结、润色或翻译，结果显示在岛上" },
    command: { title: "跑一条命令", hint: "在电脑上运行一个程序，看它的输出" },
    blank: { title: "空白", hint: "从一步开始自己搭" },
  },
  samplesTitle: "官方样板",
  samplesHint: "点一个就照着它新建一份自己的，改好再存。除了「在 VS Code 打开路径」，插件市场的「动作」里也能直接装。",
  mineTitle: "我的动作",
  marketTitle: "从市场装的",
  brokenTitle: "读不了的动作文件",
  brokenHint: "这些文件没有加载，文件还在动作目录里。",
  empty: "还没有动作，从上面的模板建一个。",
  loadFailed: (reason) => `读不到动作：${reason}`,
  hostOff: "插件没在运行，重启浮屿再试。",
  stateUnreadable: "暂时读不到动作的开关和确认记录，动作先不运行。原来的设置没有改动，浮屿每分钟会再试一次。",
  risk: { none: "不连网", low: "低风险", medium: "要确认", high: "会运行程序" },
  surfaces: { clipboard: "剪贴板", selection: "划词", search: "搜索", island: "岛上按钮", hotkey: "快捷键" },
  surfacesAuto: "自动",
  readOnly: "只读",
  unavailable: "这台电脑用不了",
  missingSecrets: (names) => `还差密钥：${names}`,
  enable: (title) => `启用「${title}」`,
  shortcut: "快捷键",
  shortcutNone: "设快捷键",
  shortcutPress: "按下组合键…",
  shortcutClear: "清除快捷键",
  shortcutNeedsSurface: "从市场装的动作没写快捷键，复制一份后可以设",
  run: "试运行",
  edit: "编辑",
  view: "查看",
  share: {
    importFile: "导入文件",
    importHint: "别人发来的 .fuyuaction 文件双击就能导入，也可以拖到这一页或点「导入文件」；fuyu://action 分享链接点开也会来到这里。",
    dropHere: "松开就导入这个动作",
    importedTitle: "导入的",
    imported: (title) => `已导入「${title}」。第一次运行时还会再问你一次。`,
    unreviewed: "未经审核",
    unreviewedHint: "从文件或链接导入，没有经过浮屿市场的审核",
    exportFile: "导出文件",
    exportedFile: "已存到下载",
    copyLink: "复制链接",
    linkCopied: "已复制链接",
    linkTooLong: "动作太大，做不成链接（上限 8 KB），请导出文件发给别人。",
    dialogTitle: "导入动作",
    fromFile: (name) => `来自文件 ${name}`,
    fromLink: "来自分享链接",
    warning: "这个动作没有经过浮屿市场的审核。只导入你信任的人发来的动作，先看清下面它会做什么。",
    replaces: (title) => `你已经有「${title}」，导入会替换它。`,
    readOnlyNote: "这是市场格式的动作，导入后只能看；要改的话复制一份。",
    invalidTitle: "这不是能用的动作",
    cancel: "取消",
    confirm: "导入",
    importing: "正在导入…",
    marketTitle: "市场里还没有这个动作",
    marketBody: (id) => `动作市场还没开放，暂时装不了 ${id}。可以请作者把动作文件或分享链接发给你。`,
    gotIt: "知道了",
  },
  remove: "删除",
  removeConfirm: "删除",
  removeHint: "连同它的密钥一起删掉，不能撤销。",
  back: "返回动作列表",
  discard: "不保存，返回",
  unsaved: "有改动还没保存",
  save: "保存",
  saving: "正在保存…",
  saved: "已保存",
  saveFirst: "先保存再试运行",
  saveFailed: (reason) => `没保存：${reason}`,
  copyToEdit: "复制一份来改",
  copySuffix: "（副本）",
  readOnlyHint: "从市场装的动作只能看，复制一份后变成你自己的，不再跟着市场更新。",
  modeForm: "表单",
  modeJson: "JSON",
  basicsTitle: "基本",
  fieldTitle: "名字",
  fieldDescription: "说明",
  fieldInput: "要不要文字",
  inputText: "要一段文字",
  inputNone: "不要输入",
  fieldMatch: "什么文字才出现",
  matchAny: "任何文字",
  match: { url: "网址", email: "邮箱", number: "数字", path: "文件路径", json: "JSON", timestamp: "时间戳", regex: "符合正则" },
  fieldRegex: "正则",
  fieldSurfaces: "出现在",
  fieldKeyword: "搜索触发词",
  fieldKeywordHint: "例如 gh：在搜索里输入 gh tauri 时直接用 tauri",
  stepsTitle: "步骤",
  addStep: "加一步",
  steps: { transform: "改文字", show: "在岛上显示", copy: "复制", paste: "粘贴", openUrl: "打开网址", todo: "加待办", note: "写进笔记", http: "发请求", ai: "问 AI", command: "调插件命令", run: "运行程序", branch: "条件分支", service: "调插件服务", intent: "语义分发" },
  stepNumber: (n) => `第 ${n} 步`,
  stepName: "名字",
  stepNameHint: "可选，后面的步骤用它引用这一步的结果",
  moveUp: "上移",
  moveDown: "下移",
  drag: "拖动排序",
  removeStep: "删掉这一步",
  insertVariable: "插入变量",
  variables: {
    input: "输入的文字",
    prev: "上一步的结果",
    today: "今天的日期",
    now: "现在的时间",
    param: (name) => `参数 ${name}`,
    step: (n, name) => (name ? `第 ${n} 步（${name}）的结果` : `第 ${n} 步的结果`),
  },
  fields: {
    text: "文字",
    op: "怎么改",
    pattern: "正则",
    replacement: "换成",
    ignoreCase: "不分大小写",
    group: "取第几组",
    path: "路径",
    unit: "单位",
    showActions: "结果卡上的按钮",
    showAction: { copy: "复制", paste: "粘贴", todo: "加为待办" },
    enter: "粘贴后按回车",
    url: "网址",
    site: "常用网站",
    siteCustom: "自己填",
    todoTitle: "标题",
    todoDate: "日期",
    todoProject: "项目",
    todoNote: "备注",
    append: "追加的内容",
    method: "方法",
    headers: "请求头",
    headersHint: "一行一个，写成 名字: 值",
    body: "请求体",
    pick: "从 JSON 里取",
    timeout: "超时（毫秒）",
    aiMode: "让 AI 做什么",
    aiPrompt: "提示词",
    aiCustom: "自己写提示词",
    plugin: "插件",
    command: "命令",
    args: "参数（JSON）",
    argsJsonHint: "不是合法的 JSON，先按原文保存在这里",
    program: "程序",
    runArgs: "参数",
    runArgsHint: "一行一个参数，不经过命令行解释",
    cwd: "工作目录",
    stdin: "标准输入",
  },
  ops: {
    trim: "去掉首尾空白",
    upper: "转大写",
    lower: "转小写",
    replace: "替换",
    extract: "提取",
    "url-encode": "网址编码",
    "url-decode": "网址解码",
    "base64-encode": "Base64 编码",
    "base64-decode": "Base64 解码",
    "json-format": "整理 JSON",
    "json-get": "取 JSON 里的一项",
    "timestamp-to-date": "时间戳转日期",
    "date-to-timestamp": "日期转时间戳",
    template: "按模板拼",
  },
  aiTasks: { summarize: "总结", polish: "润色", grammar: "改语法", translate: "翻译" },
  summaryTitle: "它会做什么",
  summaryRisk: (risk) => `风险：${risk}`,
  summaryDomains: (domains) => `会连接 ${domains}`,
  summaryProblems: (n) => `还有 ${n} 处要改，改好才能保存`,
  summaryStepProblems: "步骤里的问题标在对应的卡片上。",
  summaryWarnings: "提醒",
  jsonHint: "直接改动作文件，保存前一样会校验。",
  jsonInvalid: (reason) => `不是合法的 JSON：${reason}`,
  trialTitle: "试运行",
  trialHint: "会先保存，再用下面的文字真的跑一遍；打开网页、复制、加待办都会真的发生。",
  trialInput: "示例文字",
  trialRun: "试运行",
  trialCancel: "停下",
  trialRunning: (step) => (step > 0 ? `正在跑第 ${step} 步…` : "正在开始…"),
  trialDone: "跑完了",
  trialFailed: (step, type, message) => (step > 0 ? `第 ${step} 步（${type}）没成功：${message}` : `没开始：${message}`),
  trialCanceled: "已停下",
  trialNoOutput: "这一步没有输出",
  trialShown: "岛上会显示",
  trialAiLocal: "AI 在本机跑",
  trialAiCloud: "AI 在云端跑",
  trialParams: "运行前要填这些",
  trialSecrets: "还差密钥",
  trialConfirm: "第一次运行前确认一下：",
  trialConfirmCommand: "这次会运行：",
  trialAlways: "以后不再问",
  trialContinue: "继续",
  secretsTitle: "密钥",
  secretsHint: "存进系统凭据，只用在发请求的请求头和请求体里，不跟着同步。",
  secretSet: "已填",
  secretMissing: "还没填",
  secretSave: "保存",
  secretRemove: "清除",
  secretPlaceholder: "填入值",
  schedule: {
    title: "定时调度",
    hint: "常驻后台按计划自动运行已有动作，不依赖岛面板打开。",
    empty: "还没有定时动作。点右上角「新建定时」可按间隔、每日或 Cron 自动触发。",
    unreadable: "暂时读不到定时计划，原来的计划没有改动，浮屿每分钟会再试一次。",
    needActionHint: "请先在上方创建或安装至少一个动作，再为其配置定时调度。",
    add: "新建定时",
    editTitle: "编辑定时调度",
    newTitle: "新建定时调度",
    actionLabel: "触发动作",
    inputLabel: "默认输入文字（可选）",
    inputPlaceholder: "该动作需要文字输入时传入",
    kindLabel: "触发方式",
    kinds: { once: "单次", interval: "间隔", daily: "每日 / 每周", cron: "Cron" },
    onceLabel: "运行时间",
    intervalLabel: "每隔",
    intervalUnit: "分钟",
    intervalEvery: (minutes) => (minutes >= 60 && minutes % 60 === 0 ? `每 ${minutes / 60} 小时` : `每 ${minutes} 分钟`),
    dailyTimeLabel: "每天时间",
    weekdaysLabel: "重复星期",
    weekdaysHint: "不选表示每天运行",
    weekdays: ["日", "一", "二", "三", "四", "五", "六"],
    everyDay: "每天",
    cronLabel: "5 段式 Cron（分 时 日 月 周）",
    cronPlaceholder: "0 9 * * 1-5",
    cronPresets: { hourly: "每小时", weekdayMorning: "工作日 09:00", dailyEvening: "每天 18:30" },
    previewTitle: "接下来 3 次运行时间",
    previewEmpty: "暂无未来运行时间",
    catchUpLabel: "错过后开机补跑",
    catchUpHint: "关机或休眠错过计划时间后，恢复时自动补跑最近 1 次",
    catchUpTag: "错过补跑",
    missed: "已错过，没有运行",
    notifyFailureLabel: "失败时上岛提醒",
    notifyFailureHint: "定时运行失败或需要确认/密钥时在岛上弹出提示",
    nextRun: (time) => `下次：${time}`,
    lastRun: (status, time) => `上次：${status} · ${time}`,
    lastRunCatchUp: "补跑",
    states: { done: "成功", failed: "失败", canceled: "已取消", blocked: "待处理" },
    actionUnavailable: "动作未启用或不可用",
    runNow: "立即试跑",
    running: "运行中…",
    edit: "编辑",
    remove: "删除",
    removeConfirm: "确定删除",
    save: "保存定时",
    cancel: "取消",
    enable: (title) => `开启定时「${title}」`,
    summaryOnce: (time) => `单次 · ${time}`,
    summaryDaily: (days, time) => `${days} ${time}`,
    summaryCron: (expr) => `Cron · ${expr}`,
  },
};

export const en: SettingsActionsText = {
  title: "Actions",
  hint: "Chain a few steps without writing code: search, reformat, ask AI or run a command. Actions show up in the clipboard Ctrl+K panel, the selection bar and shortcuts.",
  newTitle: "New action",
  templates: {
    search: { title: "Search a site", hint: "Put the selected text in a web address and open it" },
    format: { title: "Reformat and copy", hint: "Tidy the text and put it back on the clipboard" },
    ai: { title: "Ask AI", hint: "Summarize, polish or translate, shown on the island" },
    command: { title: "Run a command", hint: "Run a program on this computer and see its output" },
    blank: { title: "Blank", hint: "Start from one step" },
  },
  samplesTitle: "Official samples",
  samplesHint: "Pick one to start your own copy, then change it and save. All but Open path in VS Code can also be installed from the Actions section of the plugin market.",
  mineTitle: "My actions",
  marketTitle: "From the market",
  brokenTitle: "Action files that could not be read",
  brokenHint: "These files were not loaded. They are still in the actions folder.",
  empty: "No actions yet. Start one from a template above.",
  loadFailed: (reason) => `Could not read the actions: ${reason}`,
  hostOff: "Plugins are not running. Restart Fuyu and try again.",
  stateUnreadable: "Can't read which actions are on and confirmed right now, so none of them run. Nothing was changed, and Fuyu tries again every minute.",
  risk: { none: "Offline", low: "Low risk", medium: "Asks first", high: "Runs programs" },
  surfaces: { clipboard: "Clipboard", selection: "Selection", search: "Search", island: "Island button", hotkey: "Shortcut" },
  surfacesAuto: "Automatic",
  readOnly: "Read-only",
  unavailable: "Not for this computer",
  missingSecrets: (names) => `Needs secrets: ${names}`,
  enable: (title) => `Turn on "${title}"`,
  shortcut: "Shortcut",
  shortcutNone: "Set shortcut",
  shortcutPress: "Press keys…",
  shortcutClear: "Clear shortcut",
  shortcutNeedsSurface: "This market action has no shortcut. Make a copy to set one",
  run: "Try",
  edit: "Edit",
  view: "View",
  share: {
    importFile: "Import file",
    importHint: "Double-click a .fuyuaction file someone sent you, drop it on this page, or use Import file. Opening a fuyu://action share link also brings you here.",
    dropHere: "Drop to import this action",
    importedTitle: "Imported",
    imported: (title) => `Imported “${title}”. It still asks you the first time it runs.`,
    unreviewed: "Not reviewed",
    unreviewedHint: "Imported from a file or link, not reviewed by the Fuyu market",
    exportFile: "Export file",
    exportedFile: "Saved to Downloads",
    copyLink: "Copy link",
    linkCopied: "Link copied",
    linkTooLong: "This action is too big for a link (8 KB at most). Export it as a file instead.",
    dialogTitle: "Import action",
    fromFile: (name) => `From the file ${name}`,
    fromLink: "From a share link",
    warning: "This action has not been reviewed by the Fuyu market. Only import actions from people you trust, and check what it does below.",
    replaces: (title) => `You already have “${title}”; importing replaces it.`,
    readOnlyNote: "This is a market-style action, so it is read-only once imported; make a copy to change it.",
    invalidTitle: "This is not a usable action",
    cancel: "Cancel",
    confirm: "Import",
    importing: "Importing…",
    marketTitle: "This action is not in the market yet",
    marketBody: (id) => `The action market is not open yet, so ${id} can't be installed. Ask its author to send you the action file or a share link.`,
    gotIt: "Got it",
  },
  remove: "Delete",
  removeConfirm: "Delete",
  removeHint: "Its secrets go too. This cannot be undone.",
  back: "Back to actions",
  discard: "Discard changes",
  unsaved: "There are unsaved changes",
  save: "Save",
  saving: "Saving…",
  saved: "Saved",
  saveFirst: "Save before trying it",
  saveFailed: (reason) => `Not saved: ${reason}`,
  copyToEdit: "Make a copy to edit",
  copySuffix: " (copy)",
  readOnlyHint: "Market actions are read-only. A copy becomes yours and no longer updates from the market.",
  modeForm: "Form",
  modeJson: "JSON",
  basicsTitle: "Basics",
  fieldTitle: "Name",
  fieldDescription: "Description",
  fieldInput: "Needs text",
  inputText: "Takes some text",
  inputNone: "No input",
  fieldMatch: "Shows for",
  matchAny: "Any text",
  match: { url: "Web addresses", email: "Emails", number: "Numbers", path: "File paths", json: "JSON", timestamp: "Timestamps", regex: "A pattern" },
  fieldRegex: "Pattern",
  fieldSurfaces: "Shows in",
  fieldKeyword: "Search keyword",
  fieldKeywordHint: "Like gh: typing gh tauri in search runs it on tauri",
  stepsTitle: "Steps",
  addStep: "Add a step",
  steps: { transform: "Change text", show: "Show on island", copy: "Copy", paste: "Paste", openUrl: "Open address", todo: "Add to-do", note: "Add to note", http: "Send request", ai: "Ask AI", command: "Plugin command", run: "Run program", branch: "Condition branch", service: "Call service", intent: "Send via intent" },
  stepNumber: (n) => `Step ${n}`,
  stepName: "Name",
  stepNameHint: "Optional. Later steps use it to refer to this step's result",
  moveUp: "Move up",
  moveDown: "Move down",
  drag: "Drag to reorder",
  removeStep: "Remove this step",
  insertVariable: "Insert variable",
  variables: {
    input: "The input text",
    prev: "The last step's result",
    today: "Today's date",
    now: "The time now",
    param: (name) => `Parameter ${name}`,
    step: (n, name) => (name ? `Result of step ${n} (${name})` : `Result of step ${n}`),
  },
  fields: {
    text: "Text",
    op: "Change",
    pattern: "Pattern",
    replacement: "Replace with",
    ignoreCase: "Ignore case",
    group: "Group",
    path: "Path",
    unit: "Unit",
    showActions: "Buttons on the result",
    showAction: { copy: "Copy", paste: "Paste", todo: "Add to-do" },
    enter: "Press Enter after pasting",
    url: "Address",
    site: "Common sites",
    siteCustom: "Custom",
    todoTitle: "Title",
    todoDate: "Date",
    todoProject: "Project",
    todoNote: "Note",
    append: "Text to add",
    method: "Method",
    headers: "Headers",
    headersHint: "One per line, as Name: value",
    body: "Body",
    pick: "Pick from JSON",
    timeout: "Timeout (ms)",
    aiMode: "What AI does",
    aiPrompt: "Prompt",
    aiCustom: "Write a prompt",
    plugin: "Plugin",
    command: "Command",
    args: "Arguments (JSON)",
    argsJsonHint: "Not valid JSON yet",
    program: "Program",
    runArgs: "Arguments",
    runArgsHint: "One argument per line, never read by a shell",
    cwd: "Working folder",
    stdin: "Standard input",
  },
  ops: {
    trim: "Trim spaces",
    upper: "Uppercase",
    lower: "Lowercase",
    replace: "Replace",
    extract: "Extract",
    "url-encode": "URL-encode",
    "url-decode": "URL-decode",
    "base64-encode": "Base64-encode",
    "base64-decode": "Base64-decode",
    "json-format": "Tidy JSON",
    "json-get": "Pick from JSON",
    "timestamp-to-date": "Timestamp to date",
    "date-to-timestamp": "Date to timestamp",
    template: "Fill a template",
  },
  aiTasks: { summarize: "Summarize", polish: "Polish", grammar: "Fix grammar", translate: "Translate" },
  summaryTitle: "What it does",
  summaryRisk: (risk) => `Risk: ${risk}`,
  summaryDomains: (domains) => `Connects to ${domains}`,
  summaryProblems: (n) => `${n} thing${n === 1 ? "" : "s"} to fix before saving`,
  summaryStepProblems: "Problems in steps are marked on their cards.",
  summaryWarnings: "Notes",
  jsonHint: "Edit the action file directly. It is checked before saving.",
  jsonInvalid: (reason) => `Not valid JSON: ${reason}`,
  trialTitle: "Try it",
  trialHint: "Saves first, then really runs with the text below: pages open, copies and to-dos really happen.",
  trialInput: "Sample text",
  trialRun: "Try it",
  trialCancel: "Stop",
  trialRunning: (step) => (step > 0 ? `Running step ${step}…` : "Starting…"),
  trialDone: "Finished",
  trialFailed: (step, type, message) => (step > 0 ? `Step ${step} (${type}) failed: ${message}` : `Did not start: ${message}`),
  trialCanceled: "Stopped",
  trialNoOutput: "No output from this step",
  trialShown: "The island shows",
  trialAiLocal: "AI ran on this computer",
  trialAiCloud: "AI ran in the cloud",
  trialParams: "Fill these in before it runs",
  trialSecrets: "Secrets still needed",
  trialConfirm: "Check before the first run:",
  trialConfirmCommand: "This run will execute:",
  trialAlways: "Don't ask again",
  trialContinue: "Continue",
  secretsTitle: "Secrets",
  secretsHint: "Kept in the system credential store and used only in request headers and bodies. Not synced.",
  secretSet: "Set",
  secretMissing: "Not set",
  secretSave: "Save",
  secretRemove: "Clear",
  secretPlaceholder: "Value",
  schedule: {
    title: "Scheduled runs",
    hint: "Run existing actions automatically in the background without opening the island.",
    empty: "No scheduled actions yet. Click Add schedule to trigger actions by interval, daily time or Cron.",
    unreadable: "Scheduled runs can't be read right now. Nothing was changed, and Fuyu tries again every minute.",
    needActionHint: "Create or install at least one action above before adding a schedule.",
    add: "Add schedule",
    editTitle: "Edit schedule",
    newTitle: "New schedule",
    actionLabel: "Action",
    inputLabel: "Default text input (optional)",
    inputPlaceholder: "Text passed when this action expects input",
    kindLabel: "Trigger",
    kinds: { once: "Once", interval: "Interval", daily: "Daily / Weekly", cron: "Cron" },
    onceLabel: "Run at",
    intervalLabel: "Every",
    intervalUnit: "minutes",
    intervalEvery: (minutes) => (minutes >= 60 && minutes % 60 === 0 ? `Every ${minutes / 60} h` : `Every ${minutes} min`),
    dailyTimeLabel: "Time",
    weekdaysLabel: "Weekdays",
    weekdaysHint: "Leave all unselected to run every day",
    weekdays: ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
    everyDay: "Daily",
    cronLabel: "5-field Cron (min hour day month weekday)",
    cronPlaceholder: "0 9 * * 1-5",
    cronPresets: { hourly: "Hourly", weekdayMorning: "Weekdays 09:00", dailyEvening: "Daily 18:30" },
    previewTitle: "Next 3 runs",
    previewEmpty: "No upcoming runs",
    catchUpLabel: "Catch up missed run",
    catchUpHint: "Run once on startup or wake if the scheduled time passed while offline",
    catchUpTag: "Catch-up",
    missed: "Missed, did not run",
    notifyFailureLabel: "Notify on island on failure",
    notifyFailureHint: "Show an island alert when a scheduled run fails or needs attention",
    nextRun: (time) => `Next: ${time}`,
    lastRun: (status, time) => `Last: ${status} · ${time}`,
    lastRunCatchUp: "catch-up",
    states: { done: "Done", failed: "Failed", canceled: "Canceled", blocked: "Needs action" },
    actionUnavailable: "Action disabled or unavailable",
    runNow: "Run now",
    running: "Running…",
    edit: "Edit",
    remove: "Remove",
    removeConfirm: "Delete",
    save: "Save schedule",
    cancel: "Cancel",
    enable: (title) => `Enable schedule for "${title}"`,
    summaryOnce: (time) => `Once · ${time}`,
    summaryDaily: (days, time) => `${days} ${time}`,
    summaryCron: (expr) => `Cron · ${expr}`,
  },
};
