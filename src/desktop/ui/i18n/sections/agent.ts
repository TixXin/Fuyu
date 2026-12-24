import { workbuddyBalanceEn, workbuddyBalanceZhCN, type WorkbuddyBalanceText } from "./workbuddyBalance.ts";
export type AgentText = {
  running: (provider: string) => string;
  failed: (provider: string) => string;
  stale: (provider: string) => string;
  idleOrDone: string;
  autoHooks: { connected: (names: string) => string; updated: (names: string) => string; body: string; join: string };
  phase: {
    running: string;
    completed: string;
    failed: string;
    stale: string;
    waiting: string;
    idle: string;
  };
  sessions: {
    title: string;
    open: string;
    empty: string;
    emptyHint: string;
    focus: (title: string) => string;
    notFound: string;
    notFoundEnded: string;
    notFoundReason: Record<"notRunning" | "hidden", (app: string) => string>;
    windowOnly: string;
    yourPrompt: (prompt: string) => string;
    activeCount: (count: number) => string;
    duration: (parts: { hours: number; minutes: number; seconds: number }) => string;
    elapsedRunning: (duration: string) => string;
    elapsedDone: (duration: string) => string;
    permissionModes: Record<"auto" | "bypass" | "acceptEdits" | "plan", string>;
    subagents: (count: number) => string;
    subagentsShow: (count: number) => string;
    subagentsHide: (count: number) => string;
    childSessions: (count: number) => string;
    childSessionsShow: (count: number) => string;
    childSessionsHide: (count: number) => string;
    childSessionsAsk: (count: number) => string;
    subagentThinking: string;
    subagentBackground: string;
    todos: (done: number, total: number) => string;
    todosCurrent: (step: string) => string;
    backgroundTasks: (count: number) => string;
    contextTokens: (size: string) => string;
    contextUsed: (percent: number, size: string) => string;
    git: {
      group: (branch: string) => string;
      unpushed: (count: number) => string;
      unpushedTitle: (count: number, branch: string) => string;
      openPr: string;
      openPrTitle: (branch: string) => string;
      pushFirst: (command: string) => string;
      viewCi: string;
      viewCiTitle: (number: number, status: string) => string;
      draft: string;
      checks: Record<"none" | "pending" | "passing" | "failing", string>;
    };
    remove: (title: string) => string;
    remoteOnly: (host: string) => string;
    thisComputer: string;
    noProject: string;
    noneWaiting: string;
    arrange: {
      label: string;
      view: string;
      sort: string;
      group: string;
      effects: string;
      hideFinished: string;
      reset: string;
      sortOptions: { status: string; recent: string; firstSeen: string };
      groupOptions: { computer: string; project: string; status: string; none: string };
      viewOptions: { focused: string; split: string; bento: string; projects: string; minimal: string };
      effectsOptions: { off: string; sparkle: string; gradient: string; orbit: string };
    };
    keepAwake: {
      label: string;
      manualLabel: string;
      autoLabel: string;
      displayLabel: string;
      on: string;
      off: string;
      presets: { off: string; "30": string; "60": string; "120": string; indefinite: string };
      status: {
        off: string;
        agentOnly: string;
        manualIndefinite: string;
        manualTimed: (remaining: string) => string;
        bothIndefinite: string;
        bothTimed: (remaining: string) => string;
        lessThanMinute: string;
        minutes: (minutes: number) => string;
        hours: (hours: number) => string;
        hoursMinutes: (hours: number, minutes: number) => string;
      };
    };
    views: {
      filterAll: string;
      filterNeed: string;
      filterRun: string;
      filterDone: string;
      filterEmpty: string;
      activeSection: (count: number) => string;
      statusSections: { need: (count: number) => string; run: (count: number) => string; review: (count: number) => string };
      recentDone: (count: number) => string;
      expand: string;
      collapse: string;
      backToList: string;
      latestReply: string;
      folderShort: string;
      projectsAll: string;
      projectsActive: string;
      projectCount: (total: number, active: number) => string;
      openFolder: string;
      keyFocus: string;
      keyArchive: string;
    };
    removed: string;
    undo: string;
    extensionHint: (editor: string) => string;
    extensionInstall: string;
    extensionInstalling: string;
    extensionDone: string;
    extensionDismiss: string;
    yourTurn: string;
    asking: string;
    askingLight: string;
    contextShort: string;
    compacting: string;
    lights: Record<"needs" | "yourTurn" | "working" | "stale" | "done" | "failed", string>;
    runsIn: (host: string) => string;
    toolCall: (tool: string) => string;
    menu: {
      label: (title: string) => string;
      focus: string;
      reveal: string;
      copyPath: string;
      copyId: string;
      archive: string;
      hideFolder: string;
      hideSimilar: (name: string) => string;
      hiddenSimilar: (name: string) => string;
      copied: string;
      revealFailed: string;
    };
    hover: {
      prompt: (prompt: string) => string;
      folder: (path: string) => string;
      remoteFolder: (host: string, path: string) => string;
      host: (host: string) => string;
      windowOnly: string;
    };
    onyx: {
      states: Record<"thinking" | "working" | "waiting" | "completed" | "failed", string>;
      progress: string;
      openConversation: string;
      command: string;
      tokensShort: (size: string) => string;
      sessionCount: (count: number) => string;
      footerLabel: string;
      stateCount: Record<"thinking" | "working" | "waiting" | "completed" | "failed", (count: number) => string>;
    };
  };
  usage: {
    of: (name: string) => string;
    hide: (name: string) => string;
    credits: (today: string, sevenDay: string) => string;
    balance: (total: string) => string;
    creditsUnit: string;
    creditsToday: (today: string) => string;
    noBalance: string;
    available: WorkbuddyBalanceText;
    viewCredits: string;
    viewCreditsOf: Record<"cn" | "ai", string>;
    viewCreditsHint: (site: string) => string;
    creditsOpenFailed: string;
    copyCreditsLink: string;
    creditsLinkCopied: string;
    balanceUnit: string;
    windowNames: Readonly<Record<string, string>>;
    layouts: Record<"strip" | "chips" | "rings" | "tiles" | "lead" | "ruler" | "table", string>;
    styles: Record<"number" | "bar" | "ring", string>;
    shows: Record<"used" | "remaining", string>;
    ringStyles: Record<"dualArc" | "multiArc" | "concentric" | "withNumber" | "hoverExpand" | "dockTray", string>;
    groups: { layout: string; style: string; show: string; ringStyle: string; sources: string; fields: string };
    remainingPercent: (percent: number) => string;
    lead: (name: string) => string;
    showAll: string;
    collapse: string;
    moreSources: (count: number) => string;
    moreWindows: (count: number) => string;
    stale: string;
    expired: (ago: string) => string;
    expiredShort: string;
    unavailable: string;
    expiredDetail: (ago: string, source: string) => string;
    expiredFix: string;
    fix: string;
    fixing: string;
    fixed: string;
    fixFailed: string;
    fiveHour: string;
    sevenDay: string;
    resetsIn: (parts: { days: number; hours: number; minutes: number }) => string;
    resetShort: (parts: { days: number; hours: number; minutes: number }) => string;
    menu: string;
    allHidden: string;
    allHiddenMenu: string;
    models: string;
    tightest: string;
    reset: string;
    costTitle: string;
    thisWeek: string;
    today: string;
    creditsTitle: string;
    balanceTitle: string;
    overview: string;
    overviewShort: string;
    overviewOpen: string;
    overviewBack: string;
    overviewEmpty: string;
    overviewSources: (count: number) => string;
    accountBalance: string;
    weeklyShort: string;
    monthlyShort: string;
    modelGroupGemini: string;
    modelGroupThirdParty: string;
    tokenHistory: {
      scanning: string;
      overviewTitle: string;
      periods: Record<"1D" | "1W" | "1M" | "1Y", string>;
      shareTitle: string;
      shareRangeLabel: string;
      shareEmpty: string;
      tokensUnit: string;
      activityTitle: string;
      activityLabel: (weeks: number) => string;
      months: readonly [string, string, string, string, string, string, string, string, string, string, string, string];
      hoverSummary: (date: string, total: string) => string;
      hoverEmpty: (date: string) => string;
      hoverBreakdown: (parts: { input: string; output: string; cache: string }) => string;
      hoverSource: (name: string, total: string) => string;
    };
  };
  empty: {
    ago: (minutes: number) => string;
    duration: (minutes: number) => string;
    sleepTitle: string;
    sleepHint: string;
    standbyTitle: string;
    standbyHint: (count: number) => string;
    standbyNone: string;
    hooksCurrent: string;
    hooksOutdated: string;
    lastSeen: (ago: string) => string;
    neverSeen: string;
    more: (count: number) => string;
    connect: string;
    recentTitle: (hours: number) => string;
    recentHidden: (count: number) => string;
    recentEnded: (ago: string) => string;
    showHidden: (count: number) => string;
    widen: (hours: number) => string;
    quotaNone: string;
    tideTitle: string;
    tideLast: (ago: string) => string;
    tideQuiet: string;
    tideGroup: (count: number, duration: string) => string;
    tideTotal: (count: number) => string;
    tideLabel: string;
    minimal: string;
  };
  approval: {
    label: (tool: string) => string;
    more: (count: number) => string;
    expand: string;
    collapse: string;
    deny: string;
    allow: string;
    allowAlways: (count: number) => string;
    allowAlwaysHint: (rules: string[]) => string;
    terminal: string;
    terminalHint: string;
    backTo: (app: string) => string;
    backToHint: (app: string) => string;
    toCursor: string;
    toCursorHint: string;
    copy: string;
    copied: string;
    files: (name: string, count: number) => string;
    diffStat: (added: number, removed: number) => string;
    diffMore: (count: number) => string;
    submittedBy: (name: string) => string;
    pluginReceipt: {
      allowed: (name: string) => string;
      allowedSession: (name: string) => string;
      denied: (name: string) => string;
      answered: (name: string) => string;
      revoke: string;
      dismiss: string;
    };
    plan: {
      headline: string;
      label: string;
      approve: string;
      acceptEdits: string;
      acceptEditsHint: string;
      reject: string;
      rejectHint: string;
      feedback: string;
      send: string;
      cancel: string;
    };
  };
  question: {
    label: string;
    other: string;
    submit: string;
  };
  ask: {
    consent: (name: string, place: string | null) => string;
    consentHint: string;
    allowOnce: string;
    allowAlways: string;
    deny: string;
    yes: string;
    no: string;
    later: string;
    laterHint: string;
    reply: string;
    send: string;
  };
  quota: {
    low: (agent: string, window: string, used: number) => string;
    reset: (agent: string, window: string) => string;
    resetEstimated: (agent: string, window: string) => string;
    fiveHour: string;
    sevenDay: string;
    thirdPartyFiveHour: string;
    thirdPartySevenDay: string;
    budget: (period: string, spent: string, budget: string) => string;
    day: string;
    week: string;
  };
  officialReset: {
    stripLabel: string;
    completed: (agent: string) => string;
    scheduled: (agent: string) => string;
    scheduledIn: (agent: string, span: string) => string;
    banked: (agent: string) => string;
    expiring: (agent: string, span: string) => string;
    expiresIn: (span: string) => string;
    holdCard: (agent: string, count: number) => string;
    holdCardIn: (agent: string, span: string, count: number) => string;
    personalExpiring: (agent: string, count: number, span: string) => string;
    windowBell: string;
    windowBellActive: (count: number) => string;
    windowBellGroup: string;
    provisional: (label: string) => string;
    shortReset: string;
    shortScheduled: string;
    shortBanked: string;
    shortExpiring: string;
    soon: string;
    inMinutes: (minutes: number) => string;
    inHours: (hours: number) => string;
    inDays: (days: number) => string;
  };
  push: Record<"waiting" | "completed" | "failed", (agent: string) => string> & { takeover: string };
};

export const zhCN: AgentText = {
  running: (provider) => `${provider} 正在运行`,
  failed: (provider) => `${provider} 运行失败`,
  stale: (provider) => `${provider} 可能已中断`,
  idleOrDone: "AI Agent 空闲或已完成",
  autoHooks: { connected: (names) => `已连接 ${names}`, updated: (names) => `已更新 ${names} 的连接`, body: "重启后生效。", join: "、" },
  phase: {
    running: "正在运行",
    completed: "已完成",
    failed: "运行失败",
    stale: "可能已中断",
    waiting: "等待确认",
    idle: "空闲",
  },
  sessions: {
    title: "Agent 会话",
    open: "查看 Agent 会话",
    empty: "最近没有 Agent 会话",
    emptyHint: "在 Claude Code 或 Codex 里开始对话后会显示在这里",
    focus: (title) => `切换到「${title}」所在的窗口`,
    notFound: "没找到对应的窗口",
    notFoundEnded: "没找到对应的窗口，会话可能已经关掉了",
    notFoundReason: {
      notRunning: (app) => `${app} 没有打开`,
      hidden: (app) => `${app} 收在托盘里，没能唤出窗口`,
    },
    windowOnly: "已切到窗口，请选会话",
    yourPrompt: (prompt) => `你：${prompt}`,
    activeCount: (count) => `${count} 个 Agent 会话正在运行，点击查看`,
    duration: ({ hours, minutes, seconds }) =>
      hours > 0 ? `${hours} 小时 ${minutes} 分` : minutes > 0 ? `${minutes} 分 ${seconds} 秒` : `${seconds} 秒`,
    elapsedRunning: (duration) => `已运行 ${duration}`,
    elapsedDone: (duration) => `用时 ${duration}`,
    permissionModes: { auto: "自动", bypass: "跳过确认", acceptEdits: "自动改文件", plan: "计划" },
    subagents: (count) => `${count} 个子 Agent`,
    subagentsShow: (count) => `展开 ${count} 个子 Agent`,
    subagentsHide: (count) => `收起 ${count} 个子 Agent`,
    childSessions: (count) => `${count} 个子会话`,
    childSessionsShow: (count) => `展开 ${count} 个子会话`,
    childSessionsHide: (count) => `收起 ${count} 个子会话`,
    childSessionsAsk: (count) => `${count} 个要你看`,
    subagentThinking: "思考中",
    subagentBackground: "后台",
    todos: (done, total) => `${done}/${total} 步`,
    todosCurrent: (step) => `正在：${step}`,
    backgroundTasks: (count) => `${count} 个后台任务`,
    contextTokens: (size) => `${size} tokens`,
    contextUsed: (percent, size) => `上下文已用 ${percent}%（${size} tokens）`,
    git: {
      group: (branch) => `分支 ${branch} 的提交和 PR`,
      unpushed: (count) => `${count} 个提交没推`,
      unpushedTitle: (count, branch) => `分支 ${branch} 上有 ${count} 个提交还没推到远程`,
      openPr: "开 PR",
      openPrTitle: (branch) => `在浏览器里为 ${branch} 开 PR，由你自己填写`,
      pushFirst: (command) => `分支还有提交没推，推送命令已复制：${command}`,
      viewCi: "看 CI",
      viewCiTitle: (number, status) => `打开 PR #${number} 的 CI 页面（${status}）`,
      draft: "草稿",
      checks: { none: "无检查", pending: "进行中", passing: "通过", failing: "失败" },
    },
    remove: (title) => `归档「${title}」`,
    remoteOnly: (host) => `没找到连着 ${host} 的终端或编辑器窗口`,
    thisComputer: "本机",
    noProject: "未知项目",
    noneWaiting: "没有等你的 Agent 会话",
    arrange: {
      label: "排列与布局",
      view: "布局",
      sort: "排序",
      group: "分组",
      effects: "动效",
      hideFinished: "隐藏已完成",
      reset: "恢复默认",
      sortOptions: { status: "状态优先", recent: "最近活动", firstSeen: "首次出现" },
      groupOptions: { computer: "按电脑", project: "按项目", status: "按状态", none: "不分组" },
      viewOptions: { focused: "分层聚焦", split: "双栏工作台", bento: "双列卡片", projects: "项目指挥台", minimal: "极简清单" },
      effectsOptions: { off: "关", sparkle: "粒子流苏", gradient: "渐变带", orbit: "流光边框" },
    },
    keepAwake: {
      label: "防休眠",
      manualLabel: "手动限时防休眠",
      autoLabel: "有 Agent 活跃时自动防休眠",
      displayLabel: "同时保持屏幕常亮",
      on: "已开",
      off: "已关",
      presets: { off: "关闭", "30": "30 分钟", "60": "1 小时", "120": "2 小时", indefinite: "一直" },
      status: {
        off: "未开启防休眠",
        agentOnly: "Agent 活跃自动防休眠中",
        manualIndefinite: "手动防休眠中（持续）",
        manualTimed: (remaining) => `手动防休眠 · 剩余 ${remaining}`,
        bothIndefinite: "Agent 与手动防休眠中",
        bothTimed: (remaining) => `Agent 活跃 + 手动剩余 ${remaining}`,
        lessThanMinute: "不足 1 分钟",
        minutes: (minutes) => `${minutes} 分钟`,
        hours: (hours) => `${hours} 小时`,
        hoursMinutes: (hours, minutes) => `${hours} 小时 ${minutes} 分`,
      },
    },
    views: {
      filterAll: "全部",
      filterNeed: "需处理",
      filterRun: "运行中",
      filterDone: "已完成",
      filterEmpty: "当前筛选下没有会话",
      activeSection: (count) => `进行中 · ${count}`,
      statusSections: { need: (count) => `等你 · ${count}`, run: (count) => `运行中 · ${count}`, review: (count) => `待审阅 · ${count}` },
      recentDone: (count) => `最近完成 · ${count}`,
      expand: "展开",
      collapse: "收起",
      backToList: "返回列表",
      latestReply: "最新回复",
      folderShort: "目录",
      projectsAll: "全部项目",
      projectsActive: "只看活跃",
      projectCount: (total, active) => (active > 0 ? `${total} 个会话 · ${active} 活跃` : `${total} 个会话`),
      openFolder: "打开目录",
      keyFocus: "跳转",
      keyArchive: "归档",
    },
    removed: "已归档",
    undo: "撤销",
    extensionHint: (editor) => `装上扩展，点会话能直接切到 ${editor} 里它的终端`,
    extensionInstall: "安装",
    extensionInstalling: "正在安装…",
    extensionDone: "已安装，重新加载编辑器窗口后生效",
    extensionDismiss: "不再提示",
    yourTurn: "等你回复",
    asking: "等你回答",
    askingLight: "等你回答问题",
    contextShort: "上下文",
    compacting: "正在压缩上下文",
    lights: { needs: "等你确认", yourTurn: "等你回复", working: "运行中", stale: "10 分钟没有动静", done: "已完成", failed: "出错了" },
    runsIn: (host) => `在 ${host} 里运行`,
    menu: {
      label: (title) => `「${title}」的更多操作`,
      focus: "跳到窗口",
      reveal: "在文件夹中显示",
      copyPath: "复制路径",
      copyId: "复制会话 id",
      archive: "归档",
      hideFolder: "隐藏这个目录的会话",
      hideSimilar: (name) => `隐藏 ${name} 这类目录的会话`,
      hiddenSimilar: (name) => `已隐藏 ${name} 这类会话`,
      copied: "已复制",
      revealFailed: "打不开这个文件夹",
    },
    hover: {
      prompt: (prompt) => `你：${prompt}`,
      folder: (path) => `目录：${path}`,
      remoteFolder: (host, path) => `目录：${host}:${path}`,
      host: (host) => `在 ${host} 里运行`,
      windowOnly: "点击只切到窗口，需手动选会话",
    },
    toolCall: (tool) => `正在调用 ${tool}`,
    onyx: {
      states: {
        thinking: "思考中",
        working: "工作中",
        waiting: "待确认",
        completed: "已完成",
        failed: "出错",
      },
      progress: "进度",
      openConversation: "打开对话",
      command: "命令",
      tokensShort: (size) => `${size} tok`,
      sessionCount: (count) => `${count} 个会话`,
      footerLabel: "会话状态汇总",
      stateCount: {
        thinking: (count) => `${count} 思考`,
        working: (count) => `${count} 工作`,
        waiting: (count) => `${count} 等待`,
        completed: (count) => `${count} 完成`,
        failed: (count) => `${count} 出错`,
      },
    },
  },
  usage: {
    of: (name) => `${name} 用量`,
    hide: (name) => `隐藏 ${name} 的额度`,
    credits: (today, sevenDay) => `已用积分：今日 ${today} · 7 天 ${sevenDay}`,
    balance: (total) => `余额 ${total}`,
    creditsUnit: "已用积分 · 7 天",
    creditsToday: (today) => `今日已用 ${today}`,
    noBalance: "读不到余额",
    available: workbuddyBalanceZhCN,
    viewCredits: "查看积分",
    viewCreditsOf: { cn: "查看国内版积分", ai: "查看国际版积分" },
    viewCreditsHint: (site) => `在浏览器里打开 ${site} 的用量页，可能要先登录`,
    creditsOpenFailed: "打不开浏览器，点这里复制网址",
    copyCreditsLink: "复制网址",
    creditsLinkCopied: "已复制",
    balanceUnit: "余额",
    windowNames: { day: "每日", month: "本月", cursorAuto: "Auto", cursorApi: "指定模型", mcpMonth: "MCP 本月", gemini5h: "Gemini 5 小时", gemini7d: "Gemini 7 天", "3p5h": "Claude / GPT 5 小时", "3p7d": "Claude / GPT 7 天" },
    layouts: { strip: "极简细条", chips: "一行胶囊", rings: "紧凑圆环", tiles: "小方块", lead: "最紧的领头", ruler: "刻度条", table: "表格" },
    styles: { number: "数字", bar: "进度条", ring: "圆环" },
    shows: { used: "已用", remaining: "剩余" },
    ringStyles: { dualArc: "上下双弧", multiArc: "多段等分", concentric: "同心双环", withNumber: "环 + 数字", hoverExpand: "悬停展开", dockTray: "托盘底座" },
    groups: { layout: "布局", style: "展示形态", show: "已用还是剩余", ringStyle: "圆环样式", sources: "数据来源", fields: "显示项" },
    remainingPercent: (percent) => `剩余 ${percent}%`,
    lead: (name) => `最紧 · ${name}`,
    showAll: "全部额度",
    collapse: "收起",
    moreSources: (count) => `还有 ${count} 家`,
    moreWindows: (count) => `还有 ${count} 项`,
    stale: "可能已过时",
    expired: (ago) => `已过期 · ${ago}`,
    expiredShort: "已过期",
    unavailable: "暂不可用",
    expiredDetail: (ago, source) => `额度已过重置时间，${ago}更新 · ${source}`,
    expiredFix: "点「修复」重新连接；终端里的 Claude Code 回复一次就更新，只用桌面端时岛每 15 分钟让 Claude Code 查一次（要开着设置 → AI Agent → 用量与会话环里的「额度旧了时补查一次」）",
    fix: "修复",
    fixing: "修复中…",
    fixed: "已修复，Claude Code 回复一次或下次补查时更新",
    fixFailed: "没修好，到设置 → AI Agent 里重新连接",
    fiveHour: "5 小时",
    sevenDay: "7 天",
    resetsIn: ({ days, hours, minutes }) =>
      days > 0 ? `${days} 天 ${hours} 小时后重置` : hours > 0 ? `${hours} 小时 ${minutes} 分后重置` : `${minutes} 分后重置`,
    resetShort: ({ days, hours, minutes }) => (days > 0 ? `${days}天${hours}小时` : hours > 0 ? `${hours}小时${minutes}分` : `${minutes}分钟`),
    menu: "调整额度显示",
    allHidden: "额度都被隐藏了",
    allHiddenMenu: "额度都被隐藏了，点右边的按钮重新选",
    models: "其他额度",
    tightest: "只看最紧的一项",
    reset: "重置时间",
    costTitle: "估算花费",
    thisWeek: "本周",
    today: "今天",
    creditsTitle: "已用积分",
    balanceTitle: "余额",
    overview: "用量总览",
    overviewShort: "总览",
    overviewOpen: "打开用量总览",
    overviewBack: "返回会话",
    overviewEmpty: "当前没有可用的额度数据",
    overviewSources: (count) => `${count} 个来源`,
    accountBalance: "账户余额",
    weeklyShort: "周",
    monthlyShort: "月",
    modelGroupGemini: "Gemini",
    modelGroupThirdParty: "Claude/GPT",
    tokenHistory: {
      scanning: "正在统计本地 Token 记录…",
      overviewTitle: "Token 概览",
      periods: { "1D": "1 天", "1W": "1 周", "1M": "1 月", "1Y": "1 年" },
      shareTitle: "按来源占比",
      shareRangeLabel: "按来源占比时间范围",
      shareEmpty: "所选时段暂无记录",
      tokensUnit: "Tokens",
      activityTitle: "活动热力图",
      activityLabel: (weeks) => `最近 ${weeks} 周每日 Token 活动热力图`,
      months: ["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"],
      hoverSummary: (date, total) => `${date} · ${total} tokens`,
      hoverEmpty: (date) => `${date} · 无记录`,
      hoverBreakdown: ({ input, output, cache }) => `输入 ${input} · 输出 ${output} · 缓存 ${cache}`,
      hoverSource: (name, total) => `${name} ${total}`,
    },
  },
  empty: {
    ago: (minutes) => (minutes < 1 ? "刚刚" : minutes < 60 ? `${minutes} 分钟前` : minutes < 1440 ? `${Math.floor(minutes / 60)} 小时前` : `${Math.floor(minutes / 1440)} 天前`),
    duration: (minutes) => (minutes < 60 ? `${minutes} 分` : minutes % 60 === 0 ? `${minutes / 60} 小时` : `${Math.floor(minutes / 60)} 小时 ${minutes % 60} 分`),
    sleepTitle: "都歇着呢",
    sleepHint: "在任意一个 Agent 里开个对话，它就会醒过来",
    standbyTitle: "没有正在跑的会话",
    standbyHint: (count) => `已连接 ${count} 家，开个对话就会出现在这里`,
    standbyNone: "还没有连接任何 Agent",
    hooksCurrent: "已连接",
    hooksOutdated: "连接需要更新",
    lastSeen: (ago) => `上次 ${ago}`,
    neverSeen: "最近没用过",
    more: (count) => `还有 ${count} 家`,
    connect: "去连接",
    recentTitle: (hours) => `${hours} 小时内没有进行中的会话`,
    recentHidden: (count) => `有 ${count} 个已结束的会话被隐藏了`,
    recentEnded: (ago) => `已结束 · ${ago}`,
    showHidden: (count) => `显示已结束的 ${count} 个`,
    widen: (hours) => `看 ${hours} 小时内`,
    quotaNone: "没有进行中的会话",
    tideTitle: "今天的潮汐",
    tideLast: (ago) => `没有进行中的会话 · 最后一次活动 ${ago}`,
    tideQuiet: "今天还没有 Agent 跑过",
    tideGroup: (count, duration) => `${count} 个 · 约 ${duration}`,
    tideTotal: (count) => `今天共 ${count} 个会话`,
    tideLabel: "今天各时段 Agent 的活动",
    minimal: "风平浪静，没有 Agent 在跑",
  },
  approval: {
    label: (tool) => `请求使用 ${tool}`,
    more: (count) => `还有 ${count} 个`,
    expand: "展开完整内容",
    collapse: "收起",
    deny: "拒绝",
    allow: "允许",
    allowAlways: (count) => (count > 1 ? `始终允许 ${count} 条` : "始终允许"),
    allowAlwaysHint: (rules) => (rules.length > 1 ? `本次会话内不再询问这 ${rules.length} 条：\n${rules.join("\n")}` : `本次会话内不再询问：${rules.join("")}`),
    terminal: "到终端",
    terminalHint: "交回终端处理，并切换到它的窗口",
    backTo: (app) => `回到 ${app}`,
    backToHint: (app) => `交回 ${app} 处理，并切换到它的窗口`,
    toCursor: "去 Cursor",
    toCursorHint: "Cursor 里也会弹出确认，在那里点运行或跳过",
    copy: "复制",
    copied: "已复制",
    files: (name, count) => `${name} 等 ${count} 个文件`,
    diffStat: (added, removed) => `新增 ${added} 行，删除 ${removed} 行`,
    diffMore: (count) => `还有 ${count} 行，复制可拿到全部`,
    submittedBy: (name) => `经插件「${name}」`,
    pluginReceipt: {
      allowed: (name) => `由插件「${name}」已允许`,
      allowedSession: (name) => `由插件「${name}」已允许（本会话）`,
      denied: (name) => `由插件「${name}」已拒绝`,
      answered: (name) => `由插件「${name}」已回答`,
      revoke: "撤销授权",
      dismiss: "知道了",
    },
    plan: {
      headline: "计划等你审阅",
      label: "审阅计划",
      approve: "批准",
      acceptEdits: "批准并自动编辑",
      acceptEditsHint: "批准计划，之后改文件不再逐个确认",
      reject: "退回",
      rejectHint: "写几句反馈，让它接着改计划",
      feedback: "想让它怎么改？",
      send: "发送反馈",
      cancel: "取消",
    },
  },
  question: {
    label: "在问你",
    other: "其他回答…",
    submit: "提交",
  },
  ask: {
    consent: (name, place) => (place ? `允许 ${name} 在 ${place} 里向你提问吗？` : `允许 ${name} 向你提问吗？`),
    consentHint: "它通过 MCP 等你在岛上回答。总是允许的可以在 设置 → AI Agent → 审批 里撤销。",
    allowOnce: "允许这一次",
    allowAlways: "总是允许",
    deny: "拒绝",
    yes: "是",
    no: "否",
    later: "稍后",
    laterHint: "先不答，它会收到「没有回答」",
    reply: "写一句回复…",
    send: "发送",
  },
  quota: {
    low: (agent, window, used) => `${agent} ${window}额度已用 ${used}%`,
    reset: (agent, window) => `${agent} ${window}额度已刷新`,
    resetEstimated: (agent, window) => `${agent} ${window}已到预计重置时间`,
    fiveHour: "5 小时",
    sevenDay: "7 天",
    thirdPartyFiveHour: "第三方 5 小时",
    thirdPartySevenDay: "第三方 7 天",
    budget: (period, spent, budget) => `${period}的 AI 花费约 ${spent}，超过预算 ${budget}`,
    day: "今天",
    week: "本周",
  },
  officialReset: {
    stripLabel: "官网额度重置动态",
    completed: (agent) => `${agent} 官网已全员重置额度`,
    scheduled: (agent) => `${agent} 官网预告即将重置额度`,
    scheduledIn: (agent, span) => `${agent} 官网预计 ${span}重置额度`,
    banked: (agent) => `${agent} 官网发放免费重置卡`,
    expiring: (agent, span) => `${agent} 免费重置卡 ${span}到期`,
    expiresIn: (span) => `${span}后到期`,
    holdCard: (agent, count) => `${agent} 即将官网重置，建议暂缓消耗 ${count} 张重置卡`,
    holdCardIn: (agent, span, count) => `${agent} 预计 ${span}官网重置，建议暂缓消耗 ${count} 张重置卡`,
    personalExpiring: (agent, count, span) => `你有 ${count} 张 ${agent} 重置卡 ${span}到期`,
    windowBell: "订阅窗口重置提醒",
    windowBellActive: (count) => `已订阅 ${count} 个窗口重置提醒`,
    windowBellGroup: "窗口重置提醒",
    provisional: (label) => `疑似：${label}`,
    shortReset: "官网重置",
    shortScheduled: "即将重置",
    shortBanked: "重置卡",
    shortExpiring: "即将到期",
    soon: "很快",
    inMinutes: (minutes) => `${minutes} 分钟后`,
    inHours: (hours) => `${hours} 小时后`,
    inDays: (days) => `${days} 天后`,
  },
  push: {
    waiting: (agent) => `${agent} 在等你确认或回答`,
    completed: (agent) => `${agent} 完成了这一轮`,
    failed: (agent) => `${agent} 出错了`,
    takeover: "📱 手机接管（接管后别再在电脑上答），依次发：",
  },
};

export const en: AgentText = {
  running: (provider) => `${provider} is running`,
  failed: (provider) => `${provider} failed`,
  stale: (provider) => `${provider} may have stalled`,
  idleOrDone: "AI Agent idle or finished",
  autoHooks: { connected: (names) => `Connected ${names}`, updated: (names) => `Updated the connection for ${names}`, body: "Restart to apply.", join: ", " },
  phase: {
    running: "Running",
    completed: "Done",
    failed: "Failed",
    stale: "Stalled",
    waiting: "Waiting for you",
    idle: "Idle",
  },
  sessions: {
    title: "Agent sessions",
    open: "Show agent sessions",
    empty: "No recent agent sessions",
    emptyHint: "Conversations in Claude Code or Codex show up here",
    focus: (title) => `Switch to the window running "${title}"`,
    notFound: "No matching window found",
    notFoundEnded: "No matching window; the session may have been closed",
    notFoundReason: {
      notRunning: (app) => `${app} is not open`,
      hidden: (app) => `${app} is in the tray; could not show its window`,
    },
    windowOnly: "Window focused; pick session",
    yourPrompt: (prompt) => `You: ${prompt}`,
    activeCount: (count) => (count === 1 ? "1 agent session running; click to view" : `${count} agent sessions running; click to view`),
    duration: ({ hours, minutes, seconds }) =>
      hours > 0 ? `${hours}h ${minutes}m` : minutes > 0 ? `${minutes}m ${seconds}s` : `${seconds}s`,
    elapsedRunning: (duration) => `running ${duration}`,
    elapsedDone: (duration) => `took ${duration}`,
    permissionModes: { auto: "Auto", bypass: "Bypass", acceptEdits: "Accept edits", plan: "Plan" },
    subagents: (count) => (count === 1 ? "1 subagent" : `${count} subagents`),
    subagentsShow: (count) => (count === 1 ? "Show 1 subagent" : `Show ${count} subagents`),
    subagentsHide: (count) => (count === 1 ? "Hide 1 subagent" : `Hide ${count} subagents`),
    childSessions: (count) => (count === 1 ? "1 child session" : `${count} child sessions`),
    childSessionsShow: (count) => (count === 1 ? "Show 1 child session" : `Show ${count} child sessions`),
    childSessionsHide: (count) => (count === 1 ? "Hide 1 child session" : `Hide ${count} child sessions`),
    childSessionsAsk: (count) => `${count} need you`,
    subagentThinking: "Thinking",
    subagentBackground: "Background",
    todos: (done, total) => `${done}/${total} steps`,
    todosCurrent: (step) => `Now: ${step}`,
    backgroundTasks: (count) => (count === 1 ? "1 background task" : `${count} background tasks`),
    contextTokens: (size) => `${size} tokens`,
    contextUsed: (percent, size) => `Context ${percent}% used (${size} tokens)`,
    git: {
      group: (branch) => `Commits and PR for branch ${branch}`,
      unpushed: (count) => (count === 1 ? "1 commit not pushed" : `${count} commits not pushed`),
      unpushedTitle: (count, branch) => (count === 1 ? `1 commit on ${branch} is not pushed yet` : `${count} commits on ${branch} are not pushed yet`),
      openPr: "Open PR",
      openPrTitle: (branch) => `Open a PR for ${branch} in the browser and fill it in yourself`,
      pushFirst: (command) => `The branch has unpushed commits. Push command copied: ${command}`,
      viewCi: "View CI",
      viewCiTitle: (number, status) => `Open the CI page of PR #${number} (${status})`,
      draft: "Draft",
      checks: { none: "No checks", pending: "Running", passing: "Passed", failing: "Failed" },
    },
    remove: (title) => `Archive "${title}"`,
    remoteOnly: (host) => `No terminal or editor window connected to ${host}`,
    thisComputer: "This computer",
    noProject: "No project",
    noneWaiting: "No agent session is waiting on you",
    arrange: {
      label: "Layout and arrange",
      view: "Layout",
      sort: "Sort",
      group: "Group",
      effects: "Effects",
      hideFinished: "Hide finished",
      reset: "Reset",
      sortOptions: { status: "Status", recent: "Recent", firstSeen: "First seen" },
      groupOptions: { computer: "Computer", project: "Project", status: "Status", none: "None" },
      viewOptions: { focused: "Focused", split: "Split", bento: "Bento", projects: "Projects", minimal: "Minimal" },
      effectsOptions: { off: "Off", sparkle: "Sparkle", gradient: "Gradient", orbit: "Orbit" },
    },
    keepAwake: {
      label: "Keep awake",
      manualLabel: "Manual keep awake timer",
      autoLabel: "Auto keep awake while an Agent is active",
      displayLabel: "Also keep display awake",
      on: "On",
      off: "Off",
      presets: { off: "Off", "30": "30m", "60": "1h", "120": "2h", indefinite: "Always" },
      status: {
        off: "Sleep allowed",
        agentOnly: "Awake while an Agent is active",
        manualIndefinite: "Manual keep awake (until off)",
        manualTimed: (remaining) => `Manual keep awake · ${remaining} left`,
        bothIndefinite: "Agent + manual keep awake",
        bothTimed: (remaining) => `Agent active + ${remaining} manual`,
        lessThanMinute: "< 1m",
        minutes: (minutes) => `${minutes}m`,
        hours: (hours) => `${hours}h`,
        hoursMinutes: (hours, minutes) => `${hours}h ${minutes}m`,
      },
    },
    views: {
      filterAll: "All",
      filterNeed: "Needs you",
      filterRun: "Running",
      filterDone: "Done",
      filterEmpty: "No sessions in this filter",
      activeSection: (count) => `Active · ${count}`,
      statusSections: { need: (count) => `Waiting on you · ${count}`, run: (count) => `Running · ${count}`, review: (count) => `To review · ${count}` },
      recentDone: (count) => `Completed · ${count}`,
      expand: "Show",
      collapse: "Hide",
      backToList: "Back to list",
      latestReply: "Latest reply",
      folderShort: "Folder",
      projectsAll: "All projects",
      projectsActive: "Active only",
      projectCount: (total, active) => (active > 0 ? `${total} · ${active} active` : `${total}`),
      openFolder: "Open folder",
      keyFocus: "Focus",
      keyArchive: "Archive",
    },
    removed: "Archived",
    undo: "Undo",
    extensionHint: (editor) => `Add the extension to jump straight to the session's terminal in ${editor}`,
    extensionInstall: "Install",
    extensionInstalling: "Installing…",
    extensionDone: "Installed; reload the editor window to use it",
    extensionDismiss: "Don't ask again",
    yourTurn: "Your turn",
    asking: "Question for you",
    askingLight: "Waiting for your answer",
    contextShort: "Context",
    compacting: "Compacting context",
    lights: { needs: "Waiting for your approval", yourTurn: "Waiting for your reply", working: "Running", stale: "No activity for 10 minutes", done: "Done", failed: "Failed" },
    runsIn: (host) => `Running in ${host}`,
    menu: {
      label: (title) => `More actions for "${title}"`,
      focus: "Go to window",
      reveal: "Show in folder",
      copyPath: "Copy path",
      copyId: "Copy session id",
      archive: "Archive",
      hideFolder: "Hide sessions in this folder",
      hideSimilar: (name) => `Hide sessions in ${name} folders`,
      hiddenSimilar: (name) => `Hid ${name} sessions`,
      copied: "Copied",
      revealFailed: "Couldn't open this folder",
    },
    hover: {
      prompt: (prompt) => `You: ${prompt}`,
      folder: (path) => `Folder: ${path}`,
      remoteFolder: (host, path) => `Folder: ${host}:${path}`,
      host: (host) => `Running in ${host}`,
      windowOnly: "Click focuses window only; pick session there",
    },
    toolCall: (tool) => `Calling ${tool}`,
    onyx: {
      states: {
        thinking: "Thinking",
        working: "Working",
        waiting: "Waiting",
        completed: "Completed",
        failed: "Failed",
      },
      progress: "Progress",
      openConversation: "Open conversation",
      command: "Command",
      tokensShort: (size) => `${size} tok`,
      sessionCount: (count) => (count === 1 ? "1 session" : `${count} sessions`),
      footerLabel: "Session status summary",
      stateCount: {
        thinking: (count) => `${count} Thinking`,
        working: (count) => `${count} Working`,
        waiting: (count) => `${count} Waiting`,
        completed: (count) => `${count} Completed`,
        failed: (count) => `${count} Failed`,
      },
    },
  },
  usage: {
    of: (name) => `${name} usage`,
    hide: (name) => `Hide ${name} usage`,
    credits: (today, sevenDay) => `Used credits: today ${today} · 7d ${sevenDay}`,
    balance: (total) => `Balance ${total}`,
    creditsUnit: "used credits · 7d",
    creditsToday: (today) => `${today} used today`,
    noBalance: "Balance n/a",
    available: workbuddyBalanceEn,
    viewCredits: "View credits",
    viewCreditsOf: { cn: "View credits (China)", ai: "View credits (global)" },
    viewCreditsHint: (site) => `Opens the usage page on ${site} in your browser; you may need to sign in`,
    creditsOpenFailed: "Browser did not open. Copy the link",
    copyCreditsLink: "Copy link",
    creditsLinkCopied: "Copied",
    balanceUnit: "balance",
    windowNames: { day: "Daily", month: "This month", cursorAuto: "Auto", cursorApi: "Named models", mcpMonth: "MCP this month", gemini5h: "Gemini 5h", gemini7d: "Gemini 7d", "3p5h": "Claude / GPT 5h", "3p7d": "Claude / GPT 7d" },
    layouts: { strip: "Minimal strip", chips: "Chips", rings: "Compact rings", tiles: "Tiles", lead: "Tightest first", ruler: "Ruler", table: "Table" },
    styles: { number: "Numbers", bar: "Bars", ring: "Rings" },
    shows: { used: "Used", remaining: "Remaining" },
    ringStyles: { dualArc: "Dual arc", multiArc: "Multi-arc", concentric: "Concentric", withNumber: "Ring + %", hoverExpand: "Hover expand", dockTray: "Dock tray" },
    groups: { layout: "Layout", style: "Style", show: "Display as", ringStyle: "Ring style", sources: "Sources", fields: "Display" },
    remainingPercent: (percent) => `${percent}% left`,
    lead: (name) => `Tightest · ${name}`,
    showAll: "All usage",
    collapse: "Less",
    moreSources: (count) => `${count} more`,
    moreWindows: (count) => `${count} more`,
    stale: "May be out of date",
    expired: (ago) => `Expired · ${ago}`,
    expiredShort: "Expired",
    unavailable: "Unavailable",
    expiredDetail: (ago, source) => `Past its reset time; updated ${ago} · ${source}`,
    expiredFix: "Click Fix to reconnect; Claude Code in a terminal updates it on its next reply, and with only the desktop app the island has Claude Code look it up every 15 minutes (keep \"check once when usage goes stale\" on under Settings → AI Agent → Usage and session rings)",
    fix: "Fix",
    fixing: "Fixing…",
    fixed: "Fixed; updates on Claude Code's next reply or the next check",
    fixFailed: "Could not fix; reconnect it under Settings → AI Agent",
    fiveHour: "5h",
    sevenDay: "7d",
    resetsIn: ({ days, hours, minutes }) => (days > 0 ? `resets in ${days}d${hours}h` : hours > 0 ? `resets in ${hours}h${minutes}m` : `resets in ${minutes}m`),
    resetShort: ({ days, hours, minutes }) => (days > 0 ? `${days}d ${hours}h` : hours > 0 ? `${hours}h ${minutes}m` : `${minutes}m`),
    menu: "Choose what usage to show",
    allHidden: "All usage is hidden",
    allHiddenMenu: "All usage is hidden. Use the button on the right to pick again",
    models: "Other limits",
    tightest: "Only the tightest",
    reset: "Reset time",
    costTitle: "Estimated spend",
    thisWeek: "This week",
    today: "Today",
    creditsTitle: "Used credits",
    balanceTitle: "Balance",
    overview: "Quota overview",
    overviewShort: "Overview",
    overviewOpen: "Open quota overview",
    overviewBack: "Sessions",
    overviewEmpty: "No quota data available",
    overviewSources: (count) => (count === 1 ? "1 source" : `${count} sources`),
    accountBalance: "Account balance",
    weeklyShort: "Weekly",
    monthlyShort: "Monthly",
    modelGroupGemini: "Gemini",
    modelGroupThirdParty: "Claude/GPT",
    tokenHistory: {
      scanning: "Scanning local token logs…",
      overviewTitle: "Token overview",
      periods: { "1D": "1 day", "1W": "1 week", "1M": "1 month", "1Y": "1 year" },
      shareTitle: "Share by reporting source",
      shareRangeLabel: "Source share range",
      shareEmpty: "No activity in this range",
      tokensUnit: "Tokens",
      activityTitle: "Token activity",
      activityLabel: (weeks) => `Daily token activity over the last ${weeks} weeks`,
      months: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
      hoverSummary: (date, total) => `${date} · ${total} tokens`,
      hoverEmpty: (date) => `${date} · No activity`,
      hoverBreakdown: ({ input, output, cache }) => `Input ${input} · Output ${output} · Cache ${cache}`,
      hoverSource: (name, total) => `${name} ${total}`,
    },
  },
  empty: {
    ago: (minutes) => (minutes < 1 ? "just now" : minutes < 60 ? `${minutes}m ago` : minutes < 1440 ? `${Math.floor(minutes / 60)}h ago` : `${Math.floor(minutes / 1440)}d ago`),
    duration: (minutes) => (minutes < 60 ? `${minutes}m` : minutes % 60 === 0 ? `${minutes / 60}h` : `${Math.floor(minutes / 60)}h ${minutes % 60}m`),
    sleepTitle: "All quiet",
    sleepHint: "Start a conversation in any agent to wake it up",
    standbyTitle: "No sessions running",
    standbyHint: (count) => `${count} connected. Start a conversation and it shows up here`,
    standbyNone: "No agents connected yet",
    hooksCurrent: "Connected",
    hooksOutdated: "Connection needs an update",
    lastSeen: (ago) => `Last ${ago}`,
    neverSeen: "Not used lately",
    more: (count) => `${count} more`,
    connect: "Connect",
    recentTitle: (hours) => `No running sessions in the last ${hours}h`,
    recentHidden: (count) => (count === 1 ? "1 finished session is hidden" : `${count} finished sessions are hidden`),
    recentEnded: (ago) => `Ended ${ago}`,
    showHidden: (count) => `Show ${count} finished`,
    widen: (hours) => `Last ${hours}h`,
    quotaNone: "No running sessions",
    tideTitle: "Today's tide",
    tideLast: (ago) => `No running sessions · last active ${ago}`,
    tideQuiet: "No agent has run today",
    tideGroup: (count, duration) => `${count} · about ${duration}`,
    tideTotal: (count) => (count === 1 ? "1 session today" : `${count} sessions today`),
    tideLabel: "Agent activity by time of day",
    minimal: "Calm waters, no agent running",
  },
  approval: {
    label: (tool) => `Wants to use ${tool}`,
    more: (count) => `${count} more`,
    expand: "Show all of it",
    collapse: "Show less",
    deny: "Deny",
    allow: "Allow",
    allowAlways: (count) => (count > 1 ? `Always (${count})` : "Always"),
    allowAlwaysHint: (rules) => (rules.length > 1 ? `Don't ask again this session for these ${rules.length} rules:\n${rules.join("\n")}` : `Don't ask again this session: ${rules.join("")}`),
    terminal: "Terminal",
    terminalHint: "Hand it back to the terminal and switch to its window",
    backTo: (app) => `Back to ${app}`,
    backToHint: (app) => `Hand it back to ${app} and switch to its window`,
    toCursor: "Open Cursor",
    toCursorHint: "Cursor also prompts; run or skip it there",
    copy: "Copy",
    copied: "Copied",
    files: (name, count) => `${name} and ${count - 1} more`,
    diffStat: (added, removed) => `${added} added, ${removed} removed`,
    diffMore: (count) => `${count} more lines — copy to get them all`,
    submittedBy: (name) => `Via plugin "${name}"`,
    pluginReceipt: {
      allowed: (name) => `Allowed by plugin "${name}"`,
      allowedSession: (name) => `Allowed for this session by plugin "${name}"`,
      denied: (name) => `Denied by plugin "${name}"`,
      answered: (name) => `Answered by plugin "${name}"`,
      revoke: "Revoke access",
      dismiss: "Dismiss",
    },
    plan: {
      headline: "Plan ready for review",
      label: "Review the plan",
      approve: "Approve",
      acceptEdits: "Auto-accept edits",
      acceptEditsHint: "Approve the plan and stop asking before each file edit",
      reject: "Revise",
      rejectHint: "Send feedback and let it keep planning",
      feedback: "What should change?",
      send: "Send feedback",
      cancel: "Cancel",
    },
  },
  question: {
    label: "Asks you",
    other: "Something else…",
    submit: "Submit",
  },
  ask: {
    consent: (name, place) => (place ? `Let ${name} ask you questions in ${place}?` : `Let ${name} ask you questions?`),
    consentHint: "It waits for your answer on the island through MCP. Callers you always allow can be revoked in Settings → AI Agent → Approvals.",
    allowOnce: "Allow once",
    allowAlways: "Always allow",
    deny: "Deny",
    yes: "Yes",
    no: "No",
    later: "Later",
    laterHint: "Skip for now; it is told nobody answered",
    reply: "Write a reply…",
    send: "Send",
  },
  quota: {
    low: (agent, window, used) => `${agent} ${window} usage at ${used}%`,
    reset: (agent, window) => `${agent} ${window} usage reset`,
    resetEstimated: (agent, window) => `${agent} ${window} scheduled reset reached`,
    fiveHour: "5-hour",
    sevenDay: "7-day",
    thirdPartyFiveHour: "3P 5-hour",
    thirdPartySevenDay: "3P 7-day",
    budget: (period, spent, budget) => `${period} AI spend is about ${spent}, over the ${budget} budget`,
    day: "Today's",
    week: "This week's",
  },
  officialReset: {
    stripLabel: "Official quota reset updates",
    completed: (agent) => `${agent} official global quota reset`,
    scheduled: (agent) => `${agent} scheduled a global quota reset`,
    scheduledIn: (agent, span) => `${agent} global reset in ${span}`,
    banked: (agent) => `${agent} granted a free banked reset`,
    expiring: (agent, span) => `${agent} free reset expires in ${span}`,
    expiresIn: (span) => `expires in ${span}`,
    holdCard: (agent, count) => `${agent} global reset soon — hold your ${count} reset credit${count > 1 ? "s" : ""}`,
    holdCardIn: (agent, span, count) => `${agent} global reset in ${span} — hold your ${count} reset credit${count > 1 ? "s" : ""}`,
    personalExpiring: (agent, count, span) => `${count} ${agent} reset credit${count > 1 ? "s" : ""} expiring in ${span}`,
    windowBell: "Subscribe to window reset alerts",
    windowBellActive: (count) => `${count} window reset alert${count > 1 ? "s" : ""} subscribed`,
    windowBellGroup: "Window reset alerts",
    provisional: (label) => `Unconfirmed: ${label}`,
    shortReset: "Reset",
    shortScheduled: "Upcoming",
    shortBanked: "Reset card",
    shortExpiring: "Expiring",
    soon: "soon",
    inMinutes: (minutes) => `${minutes}m`,
    inHours: (hours) => `${hours}h`,
    inDays: (days) => `${days}d`,
  },
  push: {
    waiting: (agent) => `${agent} is waiting for your approval or answer`,
    completed: (agent) => `${agent} finished its turn`,
    failed: (agent) => `${agent} failed`,
    takeover: "📱 To take over on the phone (then stop answering on the computer), send in turn:",
  },
};
