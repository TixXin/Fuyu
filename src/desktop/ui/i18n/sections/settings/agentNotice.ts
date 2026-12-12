export type SettingsAgentNoticeText = {
  lookTitle: string;
  behaviorTitle: string;
  approvalTitle: string;
  reset: string;
  defaultMark: (label: string) => string;
  style: string;
  styleHint: string;
  styleOptions: Record<"status" | "compact" | "wings", string>;
  notch: string;
  notchHint: string;
  notchOptions: Record<"band" | "below", string>;
  messageLines: string;
  messageLinesHint: string;
  hoverLines: string;
  hoverLinesHint: string;
  hoverLinesAuto: string;
  linesValue: (lines: number) => string;
  linesAuto: string;
  width: string;
  widthHint: string;
  maxHeight: string;
  maxHeightHint: string;
  heightAuto: string;
  pxValue: (px: number) => string;
  commandLines: string;
  markdown: string;
  markdownHint: string;
  meta: string;
  metaOptions: Record<"hover" | "inline", string>;
  scrollbar: string;
  scrollbarOptions: Record<"auto" | "always", string>;
  started: string;
  startedOptions: Record<"everyTurn" | "newSession" | "off" | "hidden", string>;
  yourTurn: string;
  yourTurnHint: string;
  failed: string;
  untilSeen: string;
  closeAfter: (seconds: number) => string;
  completed: string;
  completedHint: string;
  hoverHold: string;
  hoverHoldHint: string;
  afterHover: string;
  afterHoverHint: string;
  hoverMax: string;
  hoverMaxHint: string;
  hoverMaxUnlimited: string;
  secondsValue: (seconds: number) => string;
  minutesValue: (minutes: number) => string;
  resizable: string;
  resizableHint: string;
  rememberSize: string;
  rememberSizeHint: string;
  recentBar: string;
  recentBarHint: string;
  recentLimit: string;
  recentLimitValue: (count: number) => string;
  click: string;
  clickHint: string;
  clickOptions: Record<"window" | "page", string>;
  stack: string;
  stackHint: string;
  stackOptions: Record<"peek" | "count" | "wings", string>;
  buttonOrder: string;
  buttonOrderOptions: Record<"allowRight" | "allowLeft", string>;
  shortcuts: string;
  shortcutsHint: string;
  footer: string;
  eventsTitle: string;
  stayHandled: string;
  audition: (sound: string) => string;
  stayTitle: string;
  stayApproval: string;
  autoExpand: {
    approval: string;
    approvalHint: string;
    question: string;
    questionHint: string;
  };
  table: {
    columns: Record<"event" | "island" | "sound" | "push", string>;
    off: string;
    turnOn: string;
    settings: string;
    volume: (percent: number) => string;
    na: string;
    follow: string;
    twin: Record<"approval" | "question", string>;
    events: Record<"waiting" | "done" | "failed" | "started" | "ack" | "compact" | "idle" | "quotaLow" | "quotaReset" | "officialReset", { title: string; hint: string }>;
    footer: string;
    soundsMoved: string;
    pushMoved: string;
    openTable: string;
  };
  officialReset: {
    title: string;
    hint: string;
    footer: string;
    enabled: string;
    enabledHint: string;
    providerTitle: (name: string) => string;
    providerHints: Record<"codex" | "antigravity" | "claude", string>;
    eventCompleted: string;
    eventCompletedHint: string;
    eventScheduled: string;
    eventScheduledHint: string;
    eventBanked: string;
    eventBankedHint: string;
    interval: string;
    intervalHint: string;
    intervalValue: (minutes: number) => string;
    pushImmediately: string;
    pushImmediatelyHint: string;
    codexOfficialUsage: string;
    codexOfficialUsageHint: string;
    checkNow: string;
    checkAction: string;
    checking: string;
    neverChecked: string;
    lastChecked: (clock: string, source: string, count: number) => string;
    baselineReady: (count: number) => string;
    checkedOk: (count: number) => string;
    failed: (reason: string) => string;
  };
  preview: {
    label: string;
    events: Record<"approval" | "question" | "yourTurn" | "done" | "failed" | "started" | "stack", string>;
    play: string;
    stop: string;
    tryOnIsland: string;
    tryHint: string;
    tryOff: string;
    tryResult: Record<"shown" | "shownCard" | "busy" | "expanded" | "muted" | "noReply", string>;
    shrunk: (percent: number) => string;
    hidden: Record<"waiting" | "approval" | "question" | "completed" | "failed" | "title" | "none", string>;
    stay: (stay: string) => string;
    hoverHold: string;
    remind: (after: string) => string;
    clickNote: Record<"window" | "page", string>;
    sound: (name: string) => string;
    steps: {
      collapsed: string;
      handled: string;
      remindSoon: (after: string) => string;
      reminded: string;
      looked: string;
      seconds: (seconds: number, shown: number) => string;
      hold: string;
      leaving: string;
      ended: string;
    };
    collapsed: string;
    running: string;
    sample: {
      prompt: string;
      approvalTitle: string;
      questionTitle: string;
      questionHeader: string;
      question: string;
      questionOptions: readonly [string, string, string];
      yourTurnTitle: string;
      yourTurnMessage: string;
      doneTitle: string;
      doneMessage: string;
      failedTitle: string;
      failedMessage: string;
      startedTitle: string;
    };
  };
};

export const zhCN: SettingsAgentNoticeText = {
  lookTitle: "通知的样子",
  behaviorTitle: "通知的行为",
  approvalTitle: "审批按钮",
  reset: "恢复默认",
  defaultMark: (label) => `${label}（默认）`,
  style: "通知样式",
  styleHint: "三套样式任选",
  styleOptions: { status: "状态优先", compact: "精简两行", wings: "两翼 + 下拉" },
  notch: "Mac 刘海时",
  notchHint: "只在 Mac 有刘海时起作用",
  notchOptions: { band: "刘海两边放标题带", below: "整条放在刘海下面" },
  messageLines: "消息正文最多显示",
  messageLinesHint: "超出在卡片里滚动；「随内容长高」到岛的最大高度为止",
  hoverLines: "悬停时展开至",
  hoverLinesHint: "鼠标放上通知后自动拉高消息区域，方便直接通读长回复",
  hoverLinesAuto: "随高度展开",
  linesValue: (lines) => `${lines} 行`,
  linesAuto: "随内容长高",
  width: "通知弹窗宽度",
  widthHint: "决定普通通知的默认宽度；也可直接拖拽通知边缘调整",
  maxHeight: "通知最大高度",
  maxHeightHint: "「自动」按行数和悬停状态自适应；设为具体像素后长回复可展开至该高度",
  heightAuto: "自动",
  pxValue: (px) => `${px} px`,
  commandLines: "运行中的命令最多显示",
  markdown: "消息按 Markdown 显示",
  markdownHint: "列表、代码块和行内代码；关掉显示纯文字",
  meta: "模型、用时、「你：」",
  metaOptions: { hover: "只在悬停卡片里", inline: "通知里也显示" },
  scrollbar: "滚动条",
  scrollbarOptions: { auto: "滚动时出现", always: "一直显示" },
  started: "开始新一轮时",
  startedOptions: { everyTurn: "每一轮都弹出", newSession: "只在新会话弹出", off: "只在收起的岛上显示标题", hidden: "不显示" },
  yourTurn: "等你回复的通知",
  yourTurnHint: "看过 = 悬停过它，或切到了那个窗口",
  failed: "出错的通知",
  untilSeen: "留到看过",
  closeAfter: (seconds) => `${seconds} 秒后收起`,
  completed: "完成的通知停留",
  completedHint: "等你确认的通知始终留到你处理",
  hoverHold: "鼠标停在岛上时暂停倒计时",
  hoverHoldHint: "阅读或滚动长回复时自动保活，避免看到一半收起",
  afterHover: "鼠标移开后再停留",
  afterHoverHint: "指针滑出通知边缘后的缓冲时长，移回即可继续阅读",
  hoverMax: "悬停保活最长时长",
  hoverMaxHint: "无滚动或操作时的兜底上限；滚动或选字会自动续期",
  hoverMaxUnlimited: "一直保持",
  secondsValue: (seconds) => `${seconds} 秒`,
  minutesValue: (minutes) => `${minutes} 分钟`,
  resizable: "允许拖拽通知边缘调整大小",
  resizableHint: "通知弹出时可拖左右边拉宽、拖底边拉高，双击边缘复位",
  rememberSize: "记住调整后的通知尺寸",
  rememberSizeHint: "关闭后仅本次通知生效，下次通知恢复默认尺寸",
  recentBar: "在 Agent 页顶部保留最近通知",
  recentBarHint: "通知自动收起后可一键回看刚才的回复，不必再去列表里翻找",
  recentLimit: "最多保留最近通知",
  recentLimitValue: (count) => `${count} 条`,
  click: "点通知",
  clickHint: "另一个去处放在右上角的小按钮",
  clickOptions: { window: "切到会话所在的窗口", page: "打开 Agent 页" },
  stack: "多个会话同时来",
  stackHint: "悬停都能展开成列表",
  stackOptions: { peek: "叠放，露出后面的边", count: "一次一条，右上角 +n", wings: "左翼图标堆" },
  buttonOrder: "按钮顺序",
  buttonOrderOptions: { allowRight: "拒绝 · 到终端 · 允许", allowLeft: "允许 · 到终端 · 拒绝" },
  shortcuts: "按钮上显示快捷键",
  shortcutsHint: "窄岛上会自动隐藏",
  footer: "「恢复默认」把这三组、各事件的停留和「开始新一轮时」改回出厂值；弹出开关和「没处理时再提醒」不变。",
  eventsTitle: "每件事从哪儿提醒你",
  stayHandled: "留到你处理",
  audition: (sound) => `试听：${sound}`,
  stayTitle: "停留多久",
  stayApproval: "等你确认的通知",
  autoExpand: {
    approval: "权限审批时自动展开岛",
    approvalHint: "需要你允许或拒绝命令、改文件时自动展开卡片；关闭后只在收起的岛上亮灯提示",
    question: "Agent 提问时自动展开岛",
    questionHint: "Agent 问你问题或轮到你回复时自动展开；关闭后只在收起的岛上亮灯与徽标提示，不打断当前输入",
  },
  table: {
    columns: { event: "事件", island: "岛上", sound: "声音", push: "手机" },
    off: "没开",
    turnOn: "打开",
    settings: "设置 ›",
    volume: (percent) => `音量 ${percent}%`,
    na: "这个渠道不管这件事",
    follow: "跟上一行",
    twin: { approval: "确认", question: "回答" },
    events: {
      waiting: { title: "等你确认或回答", hint: "要你允许一个操作，或 Agent 问了你" },
      done: { title: "完成", hint: "这一轮回复写完了" },
      failed: { title: "出错", hint: "这一轮失败或接口出错" },
      started: { title: "开始新一轮", hint: "新会话，或你发了新的提问" },
      ack: { title: "发出消息", hint: "你给会话发了新的提问" },
      compact: { title: "上下文快满", hint: "Claude Code 开始压缩上下文" },
      idle: { title: "闲置等你", hint: "完成 5 分钟后你还没看过" },
      quotaLow: { title: "额度快用完", hint: "Claude、Codex 或 Antigravity 的用量到提醒线" },
      quotaReset: { title: "额度已刷新", hint: "到过提醒线的额度重置了" },
      officialReset: { title: "官网重置额度", hint: "Codex、Antigravity 或 Claude 官网全员重置、预告或发免费重置卡" },
    },
    footer: "点一行，上面的预览演这件事。「—」是这个渠道不管这件事；声音、手机没开时那一列是灰的。",
    soundsMoved: "每件事响不响",
    pushMoved: "推哪些事",
    openTable: "在事件总表里改 ›",
  },
  officialReset: {
    title: "官网重置额度订阅",
    hint: "追踪源是 allresets.com，按厂降级到 didcodexreset.com / agyreset.com / claude-reset.com。首次开启会静默建立基线，不补推历史旧公告。",
    footer: "只读公开追踪源，不登录账号，也不自动消耗重置卡。",
    enabled: "订阅官网重置公告",
    enabledHint: "定时检查 Codex、Antigravity 与 Claude 的官方全员重置、预告与免费重置卡动态",
    providerTitle: (name) => `订阅 ${name}`,
    providerHints: {
      codex: "追踪 OpenAI Codex 全员重置、预告重置与重置卡发放",
      antigravity: "追踪 Google Antigravity（AGY）Gemini 与全模型官网重置",
      claude: "追踪 Anthropic Claude 全员重置与免费重置卡（如 clau.de/reset）",
    },
    eventCompleted: "官网全员重置（已生效）",
    eventCompletedHint: "官方确认已给全员或付费用户刷新额度时提醒",
    eventScheduled: "官网预告重置（提前 60 / 30 分钟）",
    eventScheduledHint: "官方预告即将重置前提醒，方便先用完当期余量或暂缓消耗重置卡",
    eventBanked: "免费重置卡发放与临期提醒",
    eventBankedHint: "新发放可手动兑换的重置卡，以及到期前 3 天 / 24 小时 / 1 小时提醒",
    interval: "检查间隔",
    intervalHint: "后台拉取公开重置源的频率；会自动复用浮屿的网络代理",
    intervalValue: (minutes) => `每 ${minutes} 分钟`,
    pushImmediately: "立即推手机（忽略离开时长）",
    pushImmediatelyHint: "开启手机推送后，官网重置公告不等离开电脑立即发送，避免错过临时福利",
    codexOfficialUsage: "读取 Codex 官方只读额度与重置卡",
    codexOfficialUsageHint: "只读复用 ~/.codex/auth.json 查询当前 5h/7d 额度与可用重置卡（不写回、不刷新 token，默认关闭）",
    checkNow: "同步状态",
    checkAction: "立即检查",
    checking: "检查中…",
    neverChecked: "尚未检查，点右侧可立即同步并建立基线",
    lastChecked: (clock, source, count) => `上次同步 ${clock} · 来源 ${source} · 已记录 ${count} 条动态`,
    baselineReady: (count) => `已静默建立基线（记录 ${count} 条历史动态），后续新公告将实时提醒`,
    checkedOk: (count) => `已同步最新动态（共 ${count} 条）`,
    failed: (reason) => `拉取失败：${reason}`,
  },
  preview: {
    label: "通知预览",
    events: { approval: "等你确认", question: "提问", yourTurn: "等你回复", done: "完成", failed: "出错", started: "开始新一轮", stack: "多个会话" },
    play: "播放",
    stop: "停止",
    tryOnIsland: "在岛上试一下",
    tryHint: "让岛按现在的设置弹一条测试通知并响一声，不会回复任何 Agent",
    tryOff: "这种通知现在不弹出，打开对应的开关后再试",
    tryResult: {
      shown: "测试通知已弹到岛上：不进会话列表，不推送到手机",
      shownCard: "测试通知已弹到岛上：点岛上任意按钮收起，不会回复任何 Agent，不点 30 秒后自己收起",
      busy: "岛上正有真的提醒，等它收起后再试",
      expanded: "岛展开着，收起后再试",
      muted: "岛现在不弹 Agent 提醒：游戏模式勿扰中，或 Agent 功能已关",
      noReply: "岛没有回应，确认岛在运行后再试",
    },
    shrunk: (percent) => `缩小到 ${percent}%`,
    hidden: {
      waiting: "「等你确认或回答」的岛上提醒已关，这种情况不弹出",
      approval: "「确认」的岛上自动展开已关，权限审批只在收起的岛上提示，不弹出",
      question: "「回答」的岛上自动展开已关，Agent 提问只在收起的岛上提示，不弹出",
      completed: "「完成」的岛上提醒已关，这种情况不弹出",
      failed: "「出错」的岛上提醒已关，这种情况不弹出",
      title: "开始新一轮不弹出，只在收起的岛上显示标题",
      none: "开始新一轮什么都不显示",
    },
    stay: (stay) => `停留：${stay}`,
    hoverHold: "鼠标停在岛上暂停",
    remind: (after) => `${after}再提醒一次`,
    clickNote: { window: "点通知切到会话窗口，右上角打开 Agent 页", page: "点通知打开 Agent 页，右上角切到会话窗口" },
    sound: (name) => `声音：${name}`,
    steps: {
      collapsed: "收起的岛",
      handled: "留到你处理：点卡片上的一个按钮",
      remindSoon: (after) => `${after}还没处理会再弹一次，这里缩成 3 秒`,
      reminded: "没处理，再提醒一次并再响一次；每次等待只补一次",
      looked: "留到看过：把鼠标移到卡片上再移开",
      seconds: (seconds, shown) => (shown < seconds ? `${seconds} 秒后收起，这里按 ${shown} 秒播` : `${seconds} 秒后收起`),
      hold: "把鼠标放上去，倒计时会停",
      leaving: "收起",
      ended: "演示到这里结束，真的会一直留着",
    },
    collapsed: "14:32 · 3 项待办",
    running: "运行中",
    sample: {
      prompt: "继续，做完跑一遍回归",
      approvalTitle: "修复剪贴板图片粘贴失败",
      questionTitle: "提醒设置页重做",
      questionHeader: "预览",
      question: "预览台放在哪里？",
      questionOptions: ["页面顶部，滚动时缩小", "右侧单独一栏", "不放预览"],
      yourTurnTitle: "Mac 刘海形态的弹出卡片",
      yourTurnMessage: "两种做法，选一个：\n1. **刘海两边放图标和状态**，正文从刘海下面开始\n2. **整条往下弹**，两翼空着\n\n我倾向 **1**：两翼本来就空着，而且和消息提醒一致。要改 `IslandShell.tsx` 和 `AgentAlert.css`，大约 80 行。\n\n你选哪种？",
      doneTitle: "Agent 通知：消息尽量显示全",
      doneMessage: "这一轮做完了，改了 6 个文件：\n1. `AgentSessionRow.tsx`：标题行去掉模型胶囊，挪进悬停卡\n2. `SessionBody.tsx`：最后一条消息按 Markdown 显示\n3. `AgentAlert.css`：消息最多 6 行，超出在卡片里滚动\n4. `useIslandAgentAlerts.ts`：悬停时停住倒计时\n5. 两个回归页的快照\n\n验证：\n```\npnpm check            ✓\npnpm test:regression  ✓ 14 页\n```\n**还没做**：Mac 刘海形态的标题带，等你定方向。\n\n没有提交。",
      failedTitle: "发布 0.3.11 候选版",
      failedMessage: "`pnpm release` 在上传前失败：\n```\nError: TAURI_SIGNING_PRIVATE_KEY is empty\n```\n安装包已经打好，**没有上传**，`latest.json` 也没改。",
      startedTitle: "提醒设置页重做：出预览页",
    },
  },
};

export const en: SettingsAgentNoticeText = {
  lookTitle: "Notice look",
  behaviorTitle: "Notice behavior",
  approvalTitle: "Approval buttons",
  reset: "Reset to default",
  defaultMark: (label) => `${label} (default)`,
  style: "Notice style",
  styleHint: "Pick any of the three",
  styleOptions: { status: "Status first", compact: "Compact, two lines", wings: "Wings + drop-down" },
  notch: "With a Mac notch",
  notchHint: "Title band on both sides of the notch, or the whole notice below it; Mac with a notch only",
  notchOptions: { band: "Beside the notch", below: "Below the notch" },
  messageLines: "Message shows up to",
  messageLinesHint: "Longer messages scroll inside the card; \"Fit content\" grows up to the island's maximum height",
  hoverLines: "Expand on hover to",
  hoverLinesHint: "Automatically expands the message area while the pointer rests on the notice",
  hoverLinesAuto: "Fill height",
  linesValue: (lines) => (lines === 1 ? "1 line" : `${lines} lines`),
  linesAuto: "Fit content",
  width: "Notice width",
  widthHint: "Default width for agent notices; you can also drag the edges directly",
  maxHeight: "Maximum notice height",
  maxHeightHint: "\"Auto\" follows line limits and hover state; a custom height lets long replies fill up to it",
  heightAuto: "Auto",
  pxValue: (px) => `${px} px`,
  commandLines: "Running command shows up to",
  markdown: "Show messages as Markdown",
  markdownHint: "Lists, code blocks and inline code; off shows plain text",
  meta: "Model, time and \"You:\"",
  metaOptions: { hover: "Hover card only", inline: "In the notice too" },
  scrollbar: "Scroll bar",
  scrollbarOptions: { auto: "While scrolling", always: "Always" },
  started: "When a new turn starts",
  startedOptions: { everyTurn: "Pop up every turn", newSession: "Pop up for new sessions", off: "Collapsed bar title", hidden: "Show nothing" },
  yourTurn: "Your-turn notices",
  yourTurnHint: "Seen means you hovered it or switched to that window",
  failed: "Failure notices",
  untilSeen: "Stay until seen",
  closeAfter: (seconds) => `Close after ${seconds} s`,
  completed: "Finished notices stay",
  completedHint: "Approval requests always stay until you handle them",
  hoverHold: "Pause the countdown while the pointer is on the island",
  hoverHoldHint: "Keeps the notice open while you read or scroll a long reply",
  afterHover: "Stay after pointer leaves",
  afterHoverHint: "Grace window after the pointer leaves the notice; move back in to keep reading",
  hoverMax: "Max idle hover hold",
  hoverMaxHint: "Safety cap when idle; scrolling or selecting text refreshes the hold automatically",
  hoverMaxUnlimited: "No limit",
  secondsValue: (seconds) => `${seconds} s`,
  minutesValue: (minutes) => `${minutes} min`,
  resizable: "Allow dragging notice edges to resize",
  resizableHint: "Drag left, right or bottom edges to resize an open notice; double-click an edge to reset",
  rememberSize: "Remember resized notice size",
  rememberSizeHint: "When off, resizing only applies to the current notice",
  recentBar: "Keep recent notices at the top of the Agent page",
  recentBarHint: "Reopen a recently dismissed notice with one click instead of hunting through the list",
  recentLimit: "Recent notices to keep",
  recentLimitValue: (count) => `${count}`,
  click: "Clicking a notice",
  clickHint: "Switch to the session's window or open the Agent page; the other one is the small button at the top right",
  clickOptions: { window: "Session window", page: "Agent page" },
  stack: "Several sessions at once",
  stackHint: "Stacked shows the edges of the ones behind; hovering always expands them into a list",
  stackOptions: { peek: "Stacked", count: "One at a time, +n", wings: "Icon pile in the wing" },
  buttonOrder: "Button order",
  buttonOrderOptions: { allowRight: "Deny · Terminal · Allow", allowLeft: "Allow · Terminal · Deny" },
  shortcuts: "Show shortcuts on buttons",
  shortcutsHint: "Hidden automatically on a narrow island",
  footer: "Reset to default restores these three groups, how long each event stays and \"When a new turn starts\"; the pop-up switches and \"Remind again\" stay as they are.",
  eventsTitle: "Where each event reaches you",
  stayHandled: "Stays until handled",
  audition: (sound) => `Play: ${sound}`,
  stayTitle: "How long notices stay",
  stayApproval: "Approval requests",
  autoExpand: {
    approval: "Auto-expand on permission approvals",
    approvalHint: "Automatically expand the island when an agent asks to run a command or edit files; when off, only the collapsed bar indicator lights up",
    question: "Auto-expand on agent questions",
    questionHint: "Automatically expand when an agent asks a question or waits for your reply; when off, only the collapsed bar badge and glow alert you without interrupting typing",
  },
  table: {
    columns: { event: "Event", island: "Island", sound: "Sound", push: "Phone" },
    off: "Off",
    turnOn: "Turn on",
    settings: "Settings ›",
    volume: (percent) => `Volume ${percent}%`,
    na: "This channel doesn't cover this event",
    follow: "Same as above",
    twin: { approval: "Approve", question: "Answer" },
    events: {
      waiting: { title: "Needs approval or an answer", hint: "It wants to run something, or the agent asked you" },
      done: { title: "Finished", hint: "The reply for this turn is done" },
      failed: { title: "Failed", hint: "The turn failed or the API returned an error" },
      started: { title: "New turn", hint: "A new session, or you sent a new prompt" },
      ack: { title: "Message sent", hint: "You sent the session a new prompt" },
      compact: { title: "Context almost full", hint: "Claude Code starts compacting the context" },
      idle: { title: "Idle, waiting for you", hint: "Finished 5 minutes ago and you haven't looked" },
      quotaLow: { title: "Quota running low", hint: "Claude, Codex, or Antigravity usage reached the alert line" },
      quotaReset: { title: "Quota reset", hint: "A quota that reached the alert line was reset" },
      officialReset: { title: "Official quota reset", hint: "Codex, Antigravity, or Claude global resets, schedules, or free reset cards" },
    },
    footer: "Click a row to play that event in the preview above. A dash means the channel doesn't cover it; a column is greyed out while sound or phone push is off.",
    soundsMoved: "Which events play a sound",
    pushMoved: "Which events are pushed",
    openTable: "Change in the event table ›",
  },
  officialReset: {
    title: "Official quota reset subscriptions",
    hint: "The feed is allresets.com, with per-provider fallback to didcodexreset.com, agyreset.com, and claude-reset.com. Enabling silently records the current baseline without replaying past posts.",
    footer: "Reads public tracker feeds only: no account sign-in and no automatic redemption.",
    enabled: "Subscribe to official reset feeds",
    enabledHint: "Poll official global resets, scheduled resets, and free reset cards for Codex, Antigravity, and Claude",
    providerTitle: (name) => `Subscribe to ${name}`,
    providerHints: {
      codex: "Track OpenAI Codex global resets, schedules, and banked reset credits",
      antigravity: "Track Google Antigravity (AGY) Gemini and model quota resets",
      claude: "Track Anthropic Claude global resets and redeemable reset grants (e.g. clau.de/reset)",
    },
    eventCompleted: "Global reset completed",
    eventCompletedHint: "Notify when a provider confirms a global quota replenishment",
    eventScheduled: "Scheduled reset (60m / 30m ahead)",
    eventScheduledHint: "Remind before a scheduled reset so you can finish remaining quota or hold reset cards",
    eventBanked: "Free reset cards & expiry alerts",
    eventBankedHint: "Notify on new redeemable reset cards and 3d / 24h / 1h before expiry",
    interval: "Check interval",
    intervalHint: "How often to poll public reset feeds; reuses Fuyu's configured network proxy",
    intervalValue: (minutes) => `Every ${minutes} min`,
    pushImmediately: "Push to phone immediately",
    pushImmediatelyHint: "Send official reset pushes without waiting for the away timer",
    codexOfficialUsage: "Read Codex official usage & reset credits",
    codexOfficialUsageHint: "Read-only lookup via ~/.codex/auth.json for fresher 5h/7d windows and banked reset credits (never writes or refreshes tokens; off by default)",
    checkNow: "Sync status",
    checkAction: "Check now",
    checking: "Checking…",
    neverChecked: "Not checked yet. Click Check now to sync and set the baseline.",
    lastChecked: (clock, source, count) => `Last synced ${clock} · ${source} · ${count} updates`,
    baselineReady: (count) => `Baseline recorded silently (${count} existing updates). Future announcements will notify you.`,
    checkedOk: (count) => `Synced latest updates (${count} total)`,
    failed: (reason) => `Sync failed: ${reason}`,
  },
  preview: {
    label: "Notice preview",
    events: { approval: "Approval", question: "Question", yourTurn: "Your turn", done: "Finished", failed: "Failed", started: "New turn", stack: "Several" },
    play: "Play",
    stop: "Stop",
    tryOnIsland: "Try on the island",
    tryHint: "The island pops a test notice with the current settings and plays its sound; no agent gets an answer",
    tryOff: "This kind of notice is off; turn its switch on to try it",
    tryResult: {
      shown: "Test notice sent to the island: it stays out of the session list and off your phone",
      shownCard: "Test notice sent to the island: any button on it closes it, no agent gets an answer, and it closes by itself after 30 s",
      busy: "The island is showing a real notice; try again once it closes",
      expanded: "The island is open; collapse it and try again",
      muted: "The island is not showing agent notices now: game mode keeps it quiet, or agents are turned off",
      noReply: "The island did not answer; check that it is running and try again",
    },
    shrunk: (percent) => `Shown at ${percent}%`,
    hidden: {
      waiting: "The island alert for \"Needs approval or an answer\" is off, so nothing pops up here",
      approval: "Auto-expand for \"Approve\" is off; permission requests stay on the collapsed bar",
      question: "Auto-expand for \"Answer\" is off; agent questions stay on the collapsed bar",
      completed: "The island alert for \"Finished\" is off, so nothing pops up here",
      failed: "The island alert for \"Failed\" is off, so nothing pops up here",
      title: "A new turn doesn't pop up; the collapsed bar shows its title",
      none: "A new turn shows nothing",
    },
    stay: (stay) => `Stays: ${stay}`,
    hoverHold: "paused while the pointer is on the island",
    remind: (after) => `reminds again ${after}`,
    clickNote: { window: "Click switches to the session's window, the corner opens the Agent page", page: "Click opens the Agent page, the corner switches to the session's window" },
    sound: (name) => `Sound: ${name}`,
    steps: {
      collapsed: "The collapsed island",
      handled: "Stays until handled: click a button on the card",
      remindSoon: (after) => `It pops up again ${after} if still waiting, shortened to 3 s here`,
      reminded: "Still waiting, so it reminds and sounds once more; once per wait",
      looked: "Stays until seen: move the pointer onto the card and away",
      seconds: (seconds, shown) => (shown < seconds ? `Closes after ${seconds} s, played in ${shown} s here` : `Closes after ${seconds} s`),
      hold: "Put the pointer on it and the countdown stops",
      leaving: "Closing",
      ended: "The demo ends here; the real one stays",
    },
    collapsed: "14:32 · 3 todos",
    running: "Running",
    sample: {
      prompt: "Go on, and run the regression pages when done",
      approvalTitle: "Fix clipboard image paste",
      questionTitle: "Redo the reminder settings",
      questionHeader: "Preview",
      question: "Where should the preview go?",
      questionOptions: ["Top of the page, shrinks on scroll", "A column on the right", "No preview"],
      yourTurnTitle: "Pop-up cards on the Mac notch",
      yourTurnMessage: "Two options, pick one:\n1. **Icon and state beside the notch**, body starts below it\n2. **Everything drops below**, the wings stay empty\n\nI lean towards **1**: the wings are empty anyway and it matches message alerts. It touches `IslandShell.tsx` and `AgentAlert.css`, about 80 lines.\n\nWhich one?",
      doneTitle: "Agent notice: show the whole message",
      doneMessage: "This turn is done, 6 files changed:\n1. `AgentSessionRow.tsx`: the model pill moved to the hover card\n2. `SessionBody.tsx`: the last message renders Markdown\n3. `AgentAlert.css`: up to 6 lines, longer ones scroll in the card\n4. `useIslandAgentAlerts.ts`: hovering pauses the countdown\n5. snapshots for two regression pages\n\nChecks:\n```\npnpm check            ✓\npnpm test:regression  ✓ 14 pages\n```\n**Not done yet**: the title band for the Mac notch, waiting on your call.\n\nNothing committed.",
      failedTitle: "Release 0.3.11 RC",
      failedMessage: "`pnpm release` failed before the upload:\n```\nError: TAURI_SIGNING_PRIVATE_KEY is empty\n```\nThe bundles are built but **not uploaded**, and `latest.json` is untouched.",
      startedTitle: "Redo the reminder settings: preview page",
    },
  },
};
