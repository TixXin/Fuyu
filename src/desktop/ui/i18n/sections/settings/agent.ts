export type SettingsAgentText = {
  hooksRemoved: string;
  clearing: string;
  clearStatus: string;
  sessionTitleSection: string;
  sessionTitle: string;
  sessionTitleHint: string;
  titleMode: string;
  titleModeHint: string;
  titleModeOptions: { changes: string; running: string };
  lightSectionTitle: string;
  lightSectionHint: string;
  lightStyle: string;
  lightStyleHint: string;
  lightStyleOptions: { mark: string; dot: string };
  lightStyleHints: { mark: string; dot: string };
  jellyStyle: string;
  jellyStyleHint: string;
  jellyDoze: string;
  jellyDozeHint: string;
  jellyStyleOptions: { vector: string; flat: string; sticker: string; mono: string; neon: string; chunky: string; fine: string };
  jellyStyleHints: { vector: string; flat: string; sticker: string; mono: string; neon: string; chunky: string; fine: string };
  agentPageSection: string;
  expandChildren: string;
  expandChildrenHint: string;
  sessionPageSection: string;
  hostDisplay: string;
  hostDisplayOptions: { both: string; icon: string; name: string; off: string };
  sessionView: string;
  sessionViewHint: string;
  sessionViewPreview: string;
  sessionViewHints: { focused: string; split: string; bento: string; projects: string; minimal: string };
  sessionPreviewSample: { waitTitle: string; runTitle: string; replyTitle: string; doneTitle: string; waitPrompt: string; replyText: string };
  archiveMotion: string;
  archiveMotionHint: string;
  archiveMotionOptions: { slide: string; dissolve: string };
  cardEffects: string;
  cardEffectsHint: string;
  cardEffectsOptions: { off: string; sparkle: string; gradient: string; orbit: string };
  hostDisplayHint: string;
  hostDisplayHintMac: string;
  sessionHours: string;
  sessionHoursOption: (hours: number) => string;
  sessionHoursHint: string;
  sessionCardSection: string;
  remoteIntroTitle: string;
  remoteIntro: string;
  remoteRequirements: string;
  remoteHostsSection: string;
  remoteHostsFooter: string;
  remoteRefresh: string;
  remoteRefreshing: string;
  remoteRefreshed: string;
  remoteEmpty: string;
  remoteEmptyHint: string;
  remoteFromConfig: string;
  remoteFetching: string;
  remoteFetchedAt: (time: string, sessions: number) => string;
  remoteFailed: (reason: string) => string;
  remoteApprovalFailed: (reason: string) => string;
  remoteOpensslMissing: string;
  remoteHooksOutdated: string;
  remoteClockOff: string;
  remoteRemove: (name: string) => string;
  remoteAdd: string;
  remoteAddHint: string;
  remoteName: string;
  remoteNamePlaceholder: string;
  remoteUser: string;
  remoteUserPlaceholder: string;
  remoteHost: string;
  remoteHostPlaceholder: string;
  remotePort: string;
  remoteSave: string;
  remoteCancel: string;
  hooks: {
    summaryFix: (count: number, names: string) => string;
    summaryScripts: string;
    summaryMissing: string;
    fixAll: string;
    installAll: string;
    working: string;
    install: string;
    fix: string;
    connected: string;
    connectedTitle: string;
    failed: (name: string, error: string) => string;
    done: (names: string) => string;
    menu: (name: string) => string;
    menuInstall: string;
    menuReinstall: string;
    turnOff: (name: string) => string;
    turnOffKeep: string;
    turnOffRemove: string;
    tips: Partial<Record<"codex" | "dsh" | "trae" | "traeCn" | "doubao" | "hermes", string>>;
    optionsSection: string;
    autoInstall: string;
    autoInstallHint: string;
    autoUpdate: string;
    autoUpdateHint: string;
    reinstallAll: string;
    reinstallAllHint: string;
    reinstallAllButton: string;
    reinstalledAll: string;
    listJoin: string;
    removeAll: string;
    removeAllHint: string;
    removeAllButton: string;
  };
  agentsSection: string;
  agentsConnectedCount: (connected: number) => string;
  moreAgents: (count: number) => string;
  showAgentsHint: string;
  hookBadgeOutdated: string;
  hookBadgeNotInstalled: string;
  hookBadgeDisabled: (agent: string) => string;
  notDetectedBadge: string;
  sessionOnlyBadge: string;
  externalBadge: string;
  hideFinished: string;
  hideFinishedHint: string;
  hideClosed: string;
  hideClosedHint: string;
  orcaSessions: string;
  orcaSessionsHint: string;
  showElapsed: string;
  showElapsedHint: string;
  showModel: string;
  showActivity: string;
  showActivityHint: string;
  cost: {
    title: string;
    hint: string;
    spentTitle: string;
    spent: (parts: { today: string; week: string; fiveHour: string }) => string;
    reading: string;
    unavailable: string;
    unpriced: (models: string) => string;
    prices: (date: string) => string;
    builtInPrices: string;
    daily: string;
    dailyHint: string;
    weekly: string;
    weeklyHint: string;
    unit: string;
    breakdownLabel: string;
    tabs: { overview: string; project: string; model: string };
    periodLabel: string;
    periods: { day: string; week: string };
    emptyDay: string;
    emptyWeek: string;
    noProject: string;
    otherItems: (count: number) => string;
    providerClaude: string;
    providerCodex: string;
    relayTitle: string;
    relayOpen: string;
    relayHint: string;
    keyLabel: (name: string) => string;
    urlLabel: (name: string) => string;
    refreshLabel: (name: string) => string;
    saved: string;
    notSaved: string;
    savedPlaceholder: string;
    emptyPlaceholder: string;
    refreshPlaceholder: string;
    refreshSavedPlaceholder: string;
    save: string;
    clear: string;
  };
  usagePageTitle: string;
  usagePageHint: string;
  usagePreview: string;
  usageShowTitle: string;
  usageShowHint: string;
  usageReading: string;
  usageNone: string;
  usageNoRead: (names: string[]) => string;
  claudeGap: {
    line: (reason: string) => string;
    reasons: Record<"signIn" | "offline" | "failed" | "expired" | "noData", string>;
    copy: string;
    copied: string;
    copyFailed: string;
    recheck: string;
    checking: string;
    wait: (seconds: number) => string;
  };
  usagePlanTag: string;
  usageCreditTag: string;
  usageProviders: string;
  usageWindows: string;
  usageWindowOptions: Record<"fiveHour" | "sevenDay" | "models", string>;
  usageTightest: string;
  usageReset: string;
  usageResetOptions: Record<"tightest" | "each" | "off", string>;
  usageStyle: string;
  usageStyleOptions: Record<"number" | "bar" | "ring", string>;
  usageShow: string;
  usageShowOptions: Record<"used" | "remaining", string>;
  usageRingStyle: string;
  usageRingStyleOptions: Record<"dualArc" | "multiArc" | "concentric" | "withNumber" | "hoverExpand" | "dockTray", string>;
  usageLayout: string;
  usageLayoutHints: Record<"strip" | "chips" | "rings" | "tiles" | "lead" | "ruler" | "table", string>;
  emptyStyle: string;
  emptyStyleHint: string;
  emptyStyleOptions: Record<"sleep" | "standby" | "recent" | "quota" | "tide" | "minimal", string>;
  emptyStyleHints: Record<"sleep" | "standby" | "recent" | "quota" | "tide" | "minimal", string>;
  emptyGroup: string;
  emptyUse: string;
  emptyInUse: string;
  emptyPrevious: string;
  emptyNext: string;
  alerts: {
    title: string;
    hint: string;
    started: string;
    startedOptions: Record<"everyTurn" | "newSession" | "off", string>;
    completed: string;
    failed: string;
    waiting: string;
    seconds: string;
    secondsValue: (seconds: number) => string;
    remind: string;
    remindDescription: string;
    remindValue: (seconds: number) => string;
    quotaSectionTitle: string;
    quota: string;
    quotaDescription: string;
    quotaValue: (percent: number) => string;
  };
  push: {
    title: string;
    enabled: string;
    enabledHint: string;
    channel: string;
    channels: Record<"bark" | "ccConnect", string>;
    ccConnect: {
      thisComputer: string;
      hostHint: string;
      projectTitle: string;
      project: (name: string, agent: string) => string;
      picked: (count: number) => string;
      projectHint: string;
      noProjects: string;
      noChats: string;
      off: string;
      offHint: string;
      refresh: string;
      reading: string;
      notRunning: string;
      program: string;
      notFound: string;
      notFoundHint: string;
      viaLocal: string;
      viaLocalHint: string;
      testBody: string;
    };
    server: string;
    serverHint: string;
    key: string;
    keyHint: string;
    keyIsSaved: string;
    keyIsSavedMac: string;
    keyPlaceholder: string;
    saveKey: string;
    clearKey: string;
    keySaved: string;
    keyCleared: string;
    events: Record<"waiting" | "completed" | "failed", string>;
    away: string;
    awayHint: string;
    awayValue: (minutes: number) => string;
    test: string;
    testAction: string;
    testTitle: string;
    testBody: string;
    testSent: string;
    hint: string;
    ccConnectHint: string;
    note: string;
    titleOnly: string;
    titleOnlyHint: string;
    ccConnectNote: string;
  };
  approval: {
    title: string;
    onIsland: string;
    whenInFront: string;
    whenInFrontHint: string;
    hint: string;
    hintMac: string;
  };
  askCallers: {
    title: string;
    hint: string;
    anyFolder: string;
    revoke: string;
  };
  approvalGrants: {
    title: string;
    hint: string;
    denyOnly: string;
    allowAndDeny: string;
    allowSessionAndDeny: string;
    revokeUnsaved: string;
    revoke: string;
  };
  filters: {
    title: string;
    hint: string;
    kinds: { folder: string; prompt: string };
    kindLabel: string;
    add: string;
    addButton: string;
    folderPlaceholder: string;
    promptPlaceholder: string;
    remove: (value: string) => string;
  };
  silentLaunch: {
    title: string;
    hint: string;
    shellLabel: string;
    shells: { sh: string; powershell: string; node: string };
    copy: string;
    copied: string;
  };
  keepAwake: {
    title: string;
    footer: string;
    autoToggle: string;
    autoHint: string;
    scopeTitle: string;
    scopeHint: string;
    scopeOptions: Record<"mobileConnected" | "always", string>;
    batteryToggle: string;
    batteryHint: string;
    displayToggle: string;
    displayHint: string;
    manualTitle: string;
  };
  mobileNewSession: {
    title: string;
    hint: string;
    enableToggle: string;
    enableWarning: string;
    confirmEnableTitle: string;
    confirmEnableBody: string;
    confirmEnableAction: string;
    confirmDisableTitle: string;
    confirmDisableStopRunning: (count: number) => string;
    confirmDisableAction: string;
    cancel: string;
    permissionCapTitle: string;
    permissionCapHint: string;
    permissionCapAcceptEditsWarn: string;
    permissionCapOptions: Record<"default" | "acceptEdits", string>;
    devicesTitle: string;
    devicesEmpty: string;
    agentsTitle: string;
    agentInstalled: string;
    agentNotInstalled: string;
    dirsTitle: (count: number) => string;
    dirsTrustNote: string;
    dirsEmpty: string;
    addDirButton: string;
    addDirTitle: string;
    allowDir: string;
    removeDir: string;
    removeDirAria: (name: string) => string;
    recentDirsTitle: string;
    dirForbidden: string;
    dirUntrusted: string;
    logsTitle: string;
    logsEmpty: string;
    clearLogs: string;
    logStarted: string;
    logPending: string;
    logDenied: (code: string) => string;
  };
  replyMarker: {
    title: string;
    toggle: string;
    hint: string;
    note: string;
    legendTurn: string;
    legendTurnHint: string;
    legendBg: string;
    legendBgHint: string;
    legendDone: string;
    legendDoneHint: string;
    filesTitle: string;
    fileInstalled: string;
    fileOutdated: string;
    filePending: string;
    fileError: string;
    fileGone: string;
    linked: (target: string) => string;
    noFiles: string;
    outdated: string;
    preview: string;
  };
  configDirs: {
    title: string;
    hint: string;
    overrideCount: (count: number) => string;
    allDefault: string;
    resetAll: string;
    showMore: (count: number) => string;
    showLess: string;
    sourceOverride: string;
    sourceEnv: (envVar: string) => string;
    sourceDefault: string;
    missingBadge: string;
    placeholder: (defaultPath: string) => string;
    browse: string;
    browseTitle: (name: string) => string;
    save: string;
    reset: string;
    saving: string;
  };
  editorExtension: {
    title: string;
    hint: string;
    note: string;
    none: string;
    installed: string;
    install: string;
    installing: string;
    noCli: string;
    done: (editor: string) => string;
  };
  hooksDevBuild: string;
  hooksEnvHome: string;
  dshBridge: string;
  remoteResult: (host: string, error: string | null) => string;
};

export const zhCN: SettingsAgentText = {
  hooksRemoved: "已从各家 AI Agent 配置中移除浮屿加的条目和脚本；正在运行的 AI Agent 重启后生效。",
  clearing: "清除中",
  clearStatus: "清除状态",
  sessionTitleSection: "会话标题",
  sessionTitle: "在收起的岛上显示会话标题",
  sessionTitleHint: "在待办的位置显示 Agent 图标和会话标题。标题直接读取 Claude Code 和 Codex 的会话记录，不连接也能用。",
  titleMode: "什么时候显示",
  titleModeHint: "有变化时：会话开始、跑完或出错时显示 4 秒，等你确认时一直显示到你处理，其余时间留给待办和中心图案。运行时一直显示：有 Agent 在运行就显示，结束 3 秒后恢复待办。",
  titleModeOptions: { changes: "有变化时", running: "运行时一直显示" },
  lightSectionTitle: "浮屿水母",
  lightSectionHint: "水母是浮屿的标志，一直待在收起的岛上。开着 Agent 时，它的颜色和动作会跟着 Agent 的状态变；样式在「岛 → 收起的岛」里水母那一项改。",
  lightStyle: "样式",
  lightStyleHint: "收起的岛上浮屿标志的样子。水母：和条上的环一样高，平时米白、偶尔游一下眨眨眼；开着 Agent 时，运行变蓝划水，等你确认变黄跳动，失败或可能中断变红皱眉，跑完变绿笑一下。圆点：极简的小圆点，开着 Agent 时按状态变色。Agent 页会话列表每行的状态灯也用这个样子。",
  lightStyleOptions: { mark: "水母", dot: "圆点" },
  lightStyleHints: { mark: "浮屿的小水母，开着 Agent 时随状态变", dot: "简洁的小圆点呼吸灯" },
  jellyStyle: "水母画风",
  jellyStyleHint: "水母出现的地方一起换：收起的岛、中心图案、首页页签、Agent 空页面和今日小组件。像素画风一格一格地动，并按屏幕像素对齐，系统缩放是 125%、175% 时会比矢量的小一圈。鼠标停在卡片上可以看各个状态的样子。Mac 菜单栏上的图标也跟着换成像素的；应用图标和 Windows 托盘图标不变。",
  jellyDoze: "深夜打瞌睡",
  jellyDozeHint: "晚上 11 点到早上 6 点，没有 Agent 在运行、也没有刚结束的会话时，收起的岛上的水母闭眼睡觉；有会话开始运行或等你处理时马上醒。",
  jellyStyleOptions: { vector: "矢量", flat: "扁平", sticker: "描边", mono: "单色", neon: "霓虹", chunky: "大颗粒", fine: "精细" },
  jellyStyleHints: { vector: "原来的圆润水母", flat: "像素，最接近原样", sticker: "像素，带深色描边", mono: "像素，只用一个颜色", neon: "像素，发光的轮廓", chunky: "像素，格子最粗", fine: "像素，格子最细" },
  agentPageSection: "Agent 页",
  expandChildren: "子 Agent / 子会话默认展开",
  expandChildrenHint: "会话行下面的子 Agent 列表和 Claude 桌面版的子会话一打开就展开。手动展开或收起过的行照你点的来。",
  sessionPageSection: "会话列表",
  hostDisplay: "会话来源",
  hostDisplayOptions: { both: "图标和名称", icon: "只显示图标", name: "只显示名称", off: "不显示" },
  sessionView: "显示方式",
  sessionViewHint: "在下面挑一种列表布局，改了马上在岛的预览里看到；在 Agent 页右上角的「排列与布局」里也能随时切换。",
  sessionViewPreview: "会话列表预览",
  sessionViewHints: {
    focused: "活跃轻卡 + 已完成静默单行",
    split: "左栏极简索引，右栏实时详情",
    bento: "紧急项置顶，双列同屏看全",
    projects: "按项目收纳，去掉重复前缀",
    minimal: "去边框胶囊，纯排版键盘流",
  },
  sessionPreviewSample: {
    waitTitle: "运行审批排查",
    runTitle: "Mac 刘海面板优化",
    replyTitle: "多窗口状态同步评审",
    doneTitle: "全面分析与后续规划",
    waitPrompt: "瘦身按推荐的来",
    replyText: "已整理三种同步方案，推荐事件广播方案，是否按方案 B 开始实现？",
  },
  archiveMotion: "归档动画",
  archiveMotionHint: "滑出：会话向右滑出再收起。粒子消散：会话从左到右化成状态颜色的粒子散开再收起。系统要求减少动画时直接移除。",
  archiveMotionOptions: { slide: "滑出", dissolve: "粒子消散" },
  cardEffects: "卡片光效",
  cardEffectsHint: "粒子流苏与渐变带只在「卡片」和「紧凑」显示方式下生效；流光边框在三种显示方式下都只给等你确认的会话加上绕边框流动的光带，减少动画时静止。",
  cardEffectsOptions: { off: "关", sparkle: "粒子流苏", gradient: "渐变带", orbit: "流光边框" },
  hostDisplayHint: "会话在哪个程序里运行，比如 Orca、Windows Terminal、VS Code、Codex。正在运行的 Claude Code 会话会自动识别；浮屿启动前就结束的会话没有来源。",
  hostDisplayHintMac: "会话在哪个程序里运行，比如 Orca、终端、iTerm、VS Code、Codex。正在运行的 Claude Code 会话会自动识别；浮屿启动前就结束的会话没有来源。",
  sessionHours: "列出多久内的会话",
  sessionHoursOption: (hours) => `最近 ${hours} 小时`,
  sessionHoursHint: "这是岛上的显示范围：最后一次活动在这段时间内的会话才会列出，后台提醒和手机端也按它取会话。想回看更早的多日历史，请安装并使用「会话历史」插件。",
  sessionCardSection: "会话卡片",
  remoteIntroTitle: "看其他电脑上的 AI 会话",
  remoteIntro: "在 Agent 页列出其他电脑上的 Claude Code、Codex、DSH 和 Antigravity CLI 会话：打开的主机，浮屿和它保持一条 ssh 连接，每 3 秒读一次它最近的会话记录，服务器上不用安装任何东西。点「连接状态」底部的「全部重新连接」后，远程的 Claude Code 能在岛上审批；远程会话不能切到它的窗口。",
  remoteRequirements: "只能用密钥登录，不会弹出密码框，先确认终端里 ssh 能直接登上去。",
  remoteHostsSection: "主机",
  remoteHostsFooter: "~/.ssh/config 里的 Host 和在这里添加的主机都列在上面，最多同时打开 8 台。",
  remoteRefresh: "立即刷新",
  remoteRefreshing: "正在刷新…",
  remoteRefreshed: "已刷新",
  remoteEmpty: "还没有主机",
  remoteEmptyHint: "在下面添加一台，或者在 ~/.ssh/config 里写好 Host 再回到这一页。",
  remoteFromConfig: "来自 ~/.ssh/config",
  remoteFetching: "正在读取…",
  remoteFetchedAt: (time, sessions) => `${time} 读取 · ${sessions} 个会话`,
  remoteFailed: (reason) => `读取失败：${reason}`,
  remoteApprovalFailed: (reason) => `审批卡片收不到这台电脑的请求，会在它的终端里确认：${reason}`,
  remoteOpensslMissing: "这台电脑上找不到 openssl，审批会留在它的终端里确认。装上 openssl 后点「立即刷新」。",
  remoteHooksOutdated: "这台电脑上的审批钩子是旧版。在「连接状态」里点「全部重新连接」，再重开那边的会话。",
  remoteClockOff: "这台电脑的时间和本机差了 5 分钟以上，审批会留在它的终端里确认。把两台电脑的时间校准后会自动恢复。",
  remoteRemove: (name) => `删除「${name}」`,
  remoteAdd: "添加主机",
  remoteAddHint: "存在浮屿自己的配置里，不会改 ~/.ssh/config。需要跳板机、指定密钥这类设置时，写进 ~/.ssh/config 更合适。",
  remoteName: "名称",
  remoteNamePlaceholder: "不填时用主机地址",
  remoteUser: "用户名",
  remoteUserPlaceholder: "不填时用本机用户名",
  remoteHost: "主机地址",
  remoteHostPlaceholder: "例如 192.168.1.20 或 dev.example.com",
  remotePort: "端口",
  remoteSave: "添加",
  remoteCancel: "取消",
  hooks: {
    summaryFix: (count, names) => `${count} 个 Agent 的连接是旧版本：${names}。修复后重启它们，“等待确认”这类新功能才会生效。`,
    summaryScripts: "浮屿的连接脚本是旧版本，状态灯可能不准。",
    summaryMissing: "还没有连接任何 Agent，状态灯和会话标题不会工作。",
    fixAll: "全部修复",
    installAll: "全部连接",
    working: "处理中",
    install: "连接",
    fix: "修复",
    connected: "已连接",
    connectedTitle: "连接已是最新",
    failed: (name, error) => `${name} 没连上：${error}`,
    done: (names) => `已处理 ${names} 的连接，重启后生效。`,
    menu: (name) => `${name} 的更多操作`,
    menuInstall: "连接",
    menuReinstall: "重新连接",
    turnOff: (name) => `关闭 ${name}？`,
    turnOffKeep: "只关闭",
    turnOffRemove: "关闭并断开连接",
    tips: {
      codex: "还差一步，在 Codex 里点信任：重新打开 Codex，看到「Hooks need review」就选「Trust all and continue」；没看到就输入 /hooks 回车，再按 T。列表里有不认识的钩子时，先选「Review hooks」看清楚。不做这一步，浮屿收不到 Codex 的状态和审批。",
      dsh: "DSH 家目录里已有自定义 cordis.patch.yml 时不会直接覆盖，装完会给出要加的几行。",
      trae: "建议在 TRAE 里设成“自动执行”，岛上点允许就能直接执行。",
      traeCn: "建议在 TRAE CN 里设成“自动执行”，岛上点允许就能直接执行。",
      doubao: "通过豆包桌面端单窗口标题识别当前对话，点卡片唤起窗口，不误识别浏览器标签页。",
      hermes: "只读本机 Hermes 根 state.db 与 profiles/*/state.db 中的会话记录。",
    },
    optionsSection: "连接设置",
    autoInstall: "自动连接新 Agent",
    autoInstallHint: "装了一家支持的 Agent 后，自动连接它，并在岛上提示。只在已经连接过 Agent 的电脑上生效，开关关掉的 Agent 不动。",
    autoUpdate: "自动更新旧版连接",
    autoUpdateHint: "浮屿升级后，已连接的 Agent 自动换成新版。",
    reinstallAll: "全部重新连接",
    reinstallAllHint: "一家一家重新连接，也包括 SSH 远程主机里的；某一家失败不影响其他家。",
    reinstallAllButton: "重新连接",
    reinstalledAll: "已全部重新连接，重启正在用的 Agent 后生效；Codex 再打开时如果出现「Hooks need review」，选「Trust all and continue」。",
    listJoin: "、",
    removeAll: "断开全部连接",
    removeAllHint: "从各家 Agent 的配置里删掉浮屿加的条目和脚本，正在运行的 Agent 重启后生效。",
    removeAllButton: "断开",
  },
  agentsSection: "连接哪些 Agent",
  agentsConnectedCount: (connected) => `已连接 ${connected} 个`,
  moreAgents: (count) => `更多支持的 Agent（${count}）`,
  showAgentsHint: "关掉的 Agent 不出现在 Agent 页，也不算进岛上的运行数量；关掉时可以顺带断开连接。",
  hookBadgeOutdated: "连接待更新",
  hookBadgeNotInstalled: "未连接",
  hookBadgeDisabled: (agent) => `已在 ${agent} 里关闭`,
  notDetectedBadge: "未检测到",
  sessionOnlyBadge: "会话记录",
  externalBadge: "外部上报",
  hideFinished: "只显示进行中的会话",
  hideFinishedHint: "隐藏已完成和失败的会话，只留正在运行、等待确认和可能中断的。",
  hideClosed: "隐藏已退出的会话",
  hideClosedHint: "Claude Code 或 Codex 已经退出的会话不再列出，SessionEnd hook 没触发也算：按进程是否还在判断，远程电脑上的 Claude Code 会话同样适用。",
  orcaSessions: "列出 Orca 里的其他会话",
  orcaSessionsHint: "开在 Orca 里、浮屿还没列出的 Agent 会话也显示，例如没连接的或不在支持名单里的，点一下跳到 Orca 里的那个聊天或终端。只读取，不改动 Orca；没开 Orca 时不运行。",
  showElapsed: "显示运行时长",
  showElapsedHint: "进行中的会话显示\"已运行多久\"，每秒更新；结束的显示这一轮\"用时多久\"。从最近一次提问开始算。",
  showModel: "显示模型和推理强度",
  showActivity: "显示最近提问和正在用的工具",
  showActivityHint: "进行中的会话在回复上方显示你最近一次的提问，运行时显示它正在调用的工具（如 Bash 命令、正在改的文件）。",
  cost: {
    title: "花费估算与预算",
    hint: "按 ccusage 的算法，用 Claude Code、Codex 本机日志里的 token 数乘模型单价估出来的花费（缓存写入、缓存读取分开计价），不是账单；订阅用户可以当作「换算成 API 价格大约多少」。",
    spentTitle: "现在的花费",
    spent: ({ today, week, fiveHour }) => `今天约 ${today} · 本周约 ${week} · 当前 5 小时约 ${fiveHour}`,
    reading: "正在读取…",
    unavailable: "读不到",
    unpriced: (models) => `这些模型没有价格，没算进去：${models}`,
    prices: (date) => `价格表 ${date} 从 LiteLLM 更新。`,
    builtInPrices: "现在用的是内置价格表，联网后每天自动更新一次。",
    daily: "每日预算",
    dailyHint: "今天的花费超过时在岛上提醒一次；0 为关",
    weekly: "每周预算",
    weeklyHint: "从周一零点算起，超过时提醒一次；0 为关",
    unit: "美元",
    breakdownLabel: "花费拆分维度",
    tabs: { overview: "总览", project: "按项目", model: "按模型" },
    periodLabel: "花费统计周期",
    periods: { day: "今日", week: "本周" },
    emptyDay: "今日暂无花费记录",
    emptyWeek: "本周暂无花费记录",
    noProject: "无项目",
    otherItems: (count) => `其余 ${count} 项`,
    providerClaude: "Claude Code",
    providerCodex: "Codex",
    relayTitle: "中转站余额",
    relayOpen: "填中转站的 Key（没用中转站不用管）",
    relayHint: "填了 Key 后，余额显示在 Agent 页顶部的额度里。Key 存在系统凭据管理器（钥匙串）里，不写进设置文件。",
    keyLabel: (name) => `${name} 的 API Key`,
    urlLabel: (name) => `${name} 的地址`,
    refreshLabel: (name) => `${name} 的 Refresh Token（可选）`,
    saved: "已保存",
    notSaved: "还没填",
    savedPlaceholder: "已保存，填新的会替换",
    emptyPlaceholder: "粘贴 API Key",
    refreshPlaceholder: "可选：Refresh Token（401 自动刷新）",
    refreshSavedPlaceholder: "Refresh Token 已保存，填新的会替换",
    save: "保存",
    clear: "清除",
  },
  usagePageTitle: "Agent 页顶部的额度",
  usagePageHint: "跟着这台电脑上开着的 Agent 走，读得到额度的才列一行。新连接的默认显示，点图标或下面的胶囊隐藏那一家，点列隐藏整列；岛上右键额度行有同样的菜单。Claude Code 读它每次回复时交给状态栏的额度（连接时接上，原来的状态栏照常显示），只用桌面端或隔得久了就让本机的 Claude Code 自己查一次，也读它自己缓存的额度和 claude-hud 的快照，Codex 读会话记录，其余几家和用量环用同一套读取；WorkBuddy 和 DeepSeek Harness 没有百分比，写的是积分和余额，GLM、Kimi 套餐在用量环里填了 Key 才有。",
  usagePreview: "额度预览",
  usageShowTitle: "显示哪家、哪些额度",
  usageShowHint: "布局、样式、重置时间也在这里调，改了马上在下面的岛上看到；某个布局用不上的选项会收起来。",
  usageReading: "正在读取额度…",
  usageNone: "这台电脑上开着的 Agent 都还读不到额度",
  usageNoRead: (names) => `现在读不到额度（没登录、没数据或数据已过期），不占位置：${names.join("、")}`,
  claudeGap: {
    line: (reason) => `Claude Code 额度：${reason}`,
    reasons: {
      signIn: "命令行还没登录订阅账号。在终端运行下面这条命令，登录后这里会自己恢复；Claude 桌面应用的登录不能共用。提示找不到命令时，先装 Claude Code 命令行",
      offline: "连不上 Anthropic，断网或代理不通；网络恢复后会自动再试",
      failed: "这次没读到额度，稍后自动再试",
      expired: "上次的额度已经过了重置时间，正在等新的；在终端的 Claude Code 里对话一次就会更新",
      noData: "还没有额度数据。在终端的 Claude Code 里对话一次就有，也可以在用量环里打开「额度旧了时补查一次」",
    },
    copy: "复制命令",
    copied: "已复制",
    copyFailed: "没复制成功",
    recheck: "重新检测",
    checking: "检测中…",
    wait: (seconds) => `刚查过，${seconds > 60 ? `${Math.ceil(seconds / 60)} 分钟` : `${seconds} 秒`}后可再查`,
  },
  usagePlanTag: "套餐",
  usageCreditTag: "积分/余额",
  usageProviders: "显示哪家",
  usageWindows: "显示哪些额度",
  usageWindowOptions: { fiveHour: "5 小时", sevenDay: "7 天", models: "其他额度" },
  usageTightest: "只看最紧的",
  usageReset: "重置时间",
  usageResetOptions: { tightest: "最紧的那项", each: "每项都写", off: "不显示" },
  usageStyle: "额度样式",
  usageStyleOptions: { number: "数字", bar: "进度条", ring: "圆环" },
  usageShow: "显示已用还是剩余",
  usageShowOptions: { used: "已用", remaining: "剩余" },
  usageRingStyle: "圆环样式",
  usageRingStyleOptions: { dualArc: "上下双弧", multiArc: "多段等分", concentric: "同心双环", withNumber: "环 + 数字", hoverExpand: "悬停展开", dockTray: "托盘底座" },
  usageLayout: "布局",
  usageLayoutHints: { strip: "无胶囊细条，最安静省空间", chips: "一家一颗，只写最紧的", rings: "图标套圆环，极省横向空间", tiles: "大数字，一眼看全", lead: "只突出最紧的一项", ruler: "都摆在一根刻度上", table: "每个窗口都列出来" },
  emptyStyle: "没有会话时显示",
  emptyStyleHint: "Agent 页上没有会话可列时的画面。",
  emptyStyleOptions: { sleep: "水母打盹", standby: "待命台", recent: "上一个会话", quota: "额度大圆环", tide: "今天的潮汐", minimal: "极简水平线" },
  emptyStyleHints: {
    sleep: "最安静的陪伴感",
    standby: "各家接好没有，一眼看出是不是没连上",
    recent: "会话被筛掉时给出「显示已结束的」按钮",
    quota: "空着时把额度放大当主角",
    tide: "今天几点有 Agent 在跑",
    minimal: "只有一行字",
  },
  emptyGroup: "没有会话时",
  emptyUse: "用这个",
  emptyInUse: "正在用这个",
  emptyPrevious: "上一个样式",
  emptyNext: "下一个样式",
  alerts: {
    title: "弹出提醒",
    hint: "收起的岛会自动打开 Agent 页。会话所在窗口已在前台、游戏模式勿扰时，或你正在用展开的岛时不弹。",
    started: "会话开始时",
    startedOptions: { everyTurn: "每一轮开始", newSession: "只在新会话开始", off: "不弹" },
    completed: "会话完成时",
    failed: "会话出错时",
    waiting: "等待你确认或回答时",
    seconds: "停留时间",
    secondsValue: (seconds) => `${seconds} 秒`,
    remind: "没处理时再提醒",
    remindDescription: "等你确认或回答的会话过了这么久还在等，再弹一次并再响一次；每次等待只补一次",
    remindValue: (seconds) => (seconds === 0 ? "不再提醒" : seconds < 60 ? `${seconds} 秒后` : `${seconds / 60} 分钟后`),
    quotaSectionTitle: "用量额度",
    quota: "额度提醒",
    quotaDescription: "Claude 或 Codex 的 5 小时、7 天用量到这条线时，在收起的岛上提醒一次；额度刷新后再提醒一次",
    quotaValue: (percent) => (percent === 0 ? "不提醒" : `用到 ${percent}%`),
  },
  push: {
    title: "手机推送",
    enabled: "推送到手机",
    enabledHint: "Agent 等你、完成或出错时推到手机：iPhone 上的 Bark，或 cc-connect 在 Telegram、Discord、飞书上的机器人",
    channel: "推送通道",
    channels: { bark: "Bark", ccConnect: "cc-connect 机器人" },
    ccConnect: {
      thisComputer: "本机",
      hostHint: "推送这台电脑上的会话",
      projectTitle: "项目",
      project: (name, agent) => `${name} · ${agent}`,
      picked: (count) => `已选 ${count} 个`,
      projectHint: "可以在几个项目里各选机器人；接管命令只附给 Agent 和会话相同的项目",
      noProjects: "还没有聊过的项目：在手机上给机器人发一句话，再点刷新。",
      noChats: "这个项目还没有聊天：在手机上给它的机器人发一句话，再点刷新。",
      off: "cc-connect 手机连接没打开",
      offHint: "先打开本页下面「cc-connect 手机连接」一节的开关。",
      refresh: "刷新",
      reading: "正在经 SSH 读取…",
      notRunning: "cc-connect 没在运行，推送会发不出去",
      program: "cc-connect 程序",
      notFound: "没找到 cc-connect",
      notFoundHint: "在下面「cc-connect 手机连接」里选这台电脑、填它的路径，或改用本机的机器人推",
      viaLocal: "改用本机的机器人推",
      viaLocalHint: "能收到推送，但不附接管命令：本机的 cc-connect 续不上另一台电脑上的会话",
      testBody: "🔔 浮屿：cc-connect 推送已接通",
    },
    server: "服务器地址",
    serverHint: "留空用 Bark 官方服务器；自建 bark-server 时填它的地址",
    key: "设备 Key",
    keyHint: "在 Bark 里复制推送地址粘贴进来，或只粘贴其中那串字母数字",
    keyIsSaved: "已保存在 Windows 凭据管理器里",
    keyIsSavedMac: "已保存在钥匙串里",
    keyPlaceholder: "https://api.day.app/xxxxxxxx",
    saveKey: "保存",
    clearKey: "清除",
    keySaved: "设备 Key 已保存。",
    keyCleared: "设备 Key 已清除。",
    events: { waiting: "等你确认或回答时", completed: "完成一轮时", failed: "出错时" },
    away: "什么时候推",
    awayHint: "锁屏立即推；没锁屏时没有键盘鼠标操作满这么久才推。离开前在电脑上看过的不再推，坐在电脑前时不打扰手机",
    awayValue: (minutes) => (minutes === 0 ? "总是推送" : `离开 ${minutes} 分钟后`),
    test: "发送测试",
    testAction: "发送",
    testTitle: "Fuyu",
    testBody: "Bark 推送已接通",
    testSent: "已发送，看看手机。",
    hint: "官方服务器由 Bark 运营；在意的话可以自建 bark-server。",
    ccConnectHint: "问题、计划或回复太长会截断。每台电脑的会话由那台电脑上的机器人发出，Agent 相同的项目还附上在手机上接管的 /cd、/switch 命令。",
    note: "推送只包含会话名称和发生了什么，不包含命令、回复或代码。",
    titleOnly: "只推标题",
    titleOnlyHint: "发到聊天里的会话通知只带标题和状态，不带回复内容、提问和正在运行的命令；手机接管用的指令照常附上。关着时发送前会打码密钥和邮箱。",
    ccConnectNote: "推送带上 Agent 的提问，会经过 Telegram、Discord 或飞书。",
  },
  approval: {
    title: "在岛上审批",
    onIsland: "在岛上允许或拒绝 Agent 的操作",
    whenInFront: "终端在前台时也在岛上弹出",
    whenInFrontHint: "关闭时，会话所在的终端或编辑器窗口在前台，就直接在终端里审批。",
    hint: "Claude Code 或 Codex 要运行命令、改文件时，岛上弹出卡片，可以允许、拒绝或交回终端（快捷键 Ctrl+Alt+Y / N / E）。卡片显示期间终端里不出审批框；2 分钟没处理、游戏模式勿扰时自动交回终端。需要先在「连接状态」里连接它。Codex 还要多一步：重新打开它，出现「Hooks need review」时选「Trust all and continue」。auto 模式自己批准的操作不会弹出。Cursor 不拦截命令，要不要确认由它自己的运行模式决定，岛上只显示状态和会话。TRAE / TRAE CN 建议在 IDE 里设为“自动执行”，这样岛上点允许即可直接执行（无需回 TRAE 再点一次），点交回才在 TRAE 弹窗。Antigravity 没有审批接口，主程序不在岛上拦它的命令，只显示状态和会话；想在岛上审批可装「Antigravity 岛上审批」实验插件。",
    hintMac: "Claude Code 或 Codex 要运行命令、改文件时，岛上弹出卡片，可以允许、拒绝或交回终端（快捷键 ⌃⌥Y / N / E）。卡片显示期间终端里不出审批框；2 分钟没处理、游戏模式勿扰时自动交回终端。需要先在「连接状态」里连接它。Codex 还要多一步：重新打开它，出现「Hooks need review」时选「Trust all and continue」。auto 模式自己批准的操作不会弹出。Cursor 不拦截命令，要不要确认由它自己的运行模式决定，岛上只显示状态和会话。TRAE / TRAE CN 建议在 IDE 里设为“自动执行”，这样岛上点允许即可直接执行（无需回 TRAE 再点一次），点交回才在 TRAE 弹窗。Antigravity 没有审批接口，主程序不在岛上拦它的命令，只显示状态和会话；想在岛上审批可装「Antigravity 岛上审批」实验插件。",
  },
  askCallers: {
    title: "可以向你提问的代理",
    hint: "代理通过 MCP 的 ask_user 在岛上问你问题。这里列出你点过「总是允许」的代理和目录，撤销后它下次提问时会先问你是否允许。",
    anyFolder: "任意目录",
    revoke: "撤销",
  },
  approvalGrants: {
    title: "已授权审批的插件",
    hint: "这些插件被允许通过 approvals/v1 代为裁决 Agent 审批请求。撤销后立即生效，插件将无法继续允许或拒绝命令。",
    denyOnly: "只允许拒绝",
    allowAndDeny: "允许和拒绝",
    allowSessionAndDeny: "允许、本会话允许和拒绝",
    revokeUnsaved: "已经收回，但没能保存，重启浮屿后可能恢复。请检查磁盘空间和权限后再收回一次。",
    revoke: "撤销",
  },
  filters: {
    title: "隐藏会话",
    hint: "符合任一条的会话在岛上完全不出现：Agent 页、会话数、收起的岛标题、提醒和音效都不算它。目录规则也隐藏它的子目录，可以用 * 代表任意字符，例如 */agy-title-* 能藏住每次换一个临时目录的脚本会话；文字规则匹配会话标题（没有标题时是第一句提示词）或最近一句提示词，不分大小写。",
    kinds: { folder: "所在目录", prompt: "标题或提示词包含" },
    kindLabel: "规则类型",
    add: "添加规则",
    addButton: "添加",
    folderPlaceholder: "例如 E:\\Projects\\scratch 或 */agy-title-*",
    promptPlaceholder: "例如 /loop",
    remove: (value) => `删除规则「${value}」`,
  },
  silentLaunch: {
    title: "静默启动",
    hint: "给脚本和插件在后台起的一次性代理（例如 agy -p、claude -p、codex exec）用：启动时带上环境变量 FUYU_AGENT_STATUS=off，浮屿见到它就直接跳过，这个会话不提醒、不响、不点亮状态灯。Antigravity 这类要连接后才上报会话的，整条不进列表；Claude Code、Codex 的会话浮屿还会从会话文件里读到，要列表里也不显示，再加一条上面的隐藏规则。只对之后启动的进程生效。",
    shellLabel: "写法",
    shells: { sh: "bash / zsh", powershell: "PowerShell", node: "Node.js" },
    copy: "复制",
    copied: "已复制",
  },
  keepAwake: {
    title: "防休眠",
    footer: "全部代理停下、手机断开或退出浮屿后，电脑自动恢复正常休眠。在岛上 Agent 页顶部也能随时开关，或设成一段时间内不休眠。",
    autoToggle: "有代理运行时保持电脑唤醒",
    autoHint: "任一 AI 代理正在运行、等你回复或待审批时阻止电脑进入睡眠（屏幕照常可以关），空闲后自动恢复。",
    scopeTitle: "生效范围",
    scopeHint: "默认仅在手机连着且代理在跑时保持唤醒，避免不用手机时电脑一直不睡；也可以改成只要有代理在跑就保持唤醒。",
    scopeOptions: { mobileConnected: "有手机连着时", always: "只要有代理在跑" },
    batteryToggle: "笔记本用电池时也保持唤醒",
    batteryHint: "默认关。笔记本不插电源时允许电脑照常休眠，避免离开后把电耗光。",
    displayToggle: "同时保持屏幕常亮",
    displayHint: "默认允许息屏，仅保持系统与网络运行；开启后同时阻止自动息屏。",
    manualTitle: "手动限时防休眠",
  },
  mobileNewSession: {
    title: "手机新建会话",
    hint: "默认关闭。只有在这里亲手开启并勾选手机、文件夹和代理后，手机才能在这台电脑后台发起新的 AI 会话；手机无法输入任意路径，也不能选跳过审批的模式。",
    enableToggle: "允许手机在这台电脑上新建 AI 会话",
    enableWarning: "仅对下面勾选的手机和文件夹生效，每次新建都会写进记录并在岛上提醒；取消勾选或解除配对会立刻停止该手机正在运行的新建会话。",
    confirmEnableTitle: "确认允许手机新建 AI 会话？",
    confirmEnableBody: "手机将能在你下面勾选的文件夹里启动所选代理并替你发第一句话。代理可以读写这些文件夹并执行命令（按权限档要求你批准；注意：你在电脑 ~/.claude/settings.json 或该目录 .claude/settings*.json 中已允许过的命令规则与已配置钩子照样生效，命中允许规则的命令不会再问）；如果在手机上同时批准操作，等同于在这些文件夹里执行命令。手机丢失请立刻在这里关闭或解除配对。",
    confirmEnableAction: "确认开启",
    confirmDisableTitle: "关闭手机新建会话？",
    confirmDisableStopRunning: (count) => `同时停止手机新建且仍在运行的会话（${count} 个）`,
    confirmDisableAction: "关闭",
    cancel: "取消",
    permissionCapTitle: "权限最多到哪一档",
    permissionCapHint: "默认只允许「每步都问」和只读计划模式；调高到「允许自动改文件」后，手机新建的会话在项目文件夹内修改、删除或移动文件时不再逐次询问。注意：已在该目录或全局 Claude 设置里允许过的命令规则与钩子仍会直接生效，不会再问。",
    permissionCapAcceptEditsWarn: "注意：允许自动改文件会放行项目文件夹内的修改、删除和移动。",
    permissionCapOptions: { default: "每步都问", acceptEdits: "允许自动改文件" },
    devicesTitle: "哪些手机可以",
    devicesEmpty: "还没有已配对的手机。请先在「插件 → 手机远控」配对手机，新配对的手机默认不会自动获得这项权限。",
    agentsTitle: "可以起哪些代理",
    agentInstalled: "已检测到",
    agentNotInstalled: "未检测到命令行",
    dirsTitle: (count) => `可以在哪些文件夹里起（${count}/20）`,
    dirsTrustNote: "只勾选你信任的项目文件夹。家目录、根目录、系统目录、浮屿数据目录和代理配置目录不允许勾选，且文件夹须先在电脑终端里用 Claude Code 打开并点过信任。",
    dirsEmpty: "还没勾选任何文件夹。",
    addDirButton: "添加文件夹…",
    addDirTitle: "选择允许手机新建会话的文件夹",
    allowDir: "允许",
    removeDir: "移除",
    removeDirAria: (name) => `移除文件夹 ${name}`,
    recentDirsTitle: "最近会话目录候选",
    dirForbidden: "受保护目录，不允许勾选",
    dirUntrusted: "需先在电脑终端用 Claude Code 打开并信任",
    logsTitle: "最近从手机新建的会话",
    logsEmpty: "还没有记录。",
    clearLogs: "清空记录",
    logStarted: "已启动",
    logPending: "启动中",
    logDenied: (code) => `已拒绝（${code}）`,
  },
  replyMarker: {
    title: "回复状态标记",
    toggle: "让 AI 代理在回复末尾标出在等什么（推荐打开）",
    hint: "打开后，会在各家 AI 代理每次都会读的说明文件末尾加一段（Claude Code 的 CLAUDE.md，Codex、opencode 和 DeepSeek Harness 的 AGENTS.md，Antigravity 的 GEMINI.md，WorkBuddy 和 CodeBuddy 的 CODEBUDDY.md，Qoder 的 AGENTS.md，Qwen Code 的 QWEN.md，Kimi Code 的 ~/.kimi-code/AGENTS.md，GitHub Copilot CLI 的 ~/.copilot/copilot-instructions.md，Droid 的 ~/.factory/AGENTS.md，pi 的 ~/.pi/agent/AGENTS.md；只动这一段，文件其他内容不动），让它每次回复的最后一行写一个符号：↩ 等你回复、⋯ 在等它自己启动的后台任务、✓ 做完了。浮屿据此区分“等你回复”和“做完了”：Agent 页、会话环，以及提醒和音效（等你回复按“等你确认或回答”弹出、用提问音效；等后台任务时不弹不响）。这一行会出现在回复里。文件其实是个链接时，写在它指向的文件里，几家指向同一份文件时只写一段。SSH 远程页里打开的电脑也会写上。只对之后开始的会话生效。",
    note: "打开后在下面这些文件的末尾加一段说明，关掉时删掉。",
    legendTurn: "等你回复",
    legendTurnHint: "弹出提醒 · 提问音效",
    legendBg: "等后台任务",
    legendBgHint: "保持运行 · 不打扰",
    legendDone: "做完了",
    legendDoneHint: "标为完成 · 完成提醒",
    filesTitle: "会写进这些文件",
    fileInstalled: "已写入",
    fileOutdated: "待更新",
    filePending: "未写入",
    fileError: "异常",
    fileGone: "这个文件指向的位置已经不在了",
    linked: (target) => `实际写在 ${target}`,
    noFiles: "本机没有找到这几家 AI 代理。",
    outdated: "说明是旧版本，或者还在旧的规则文件 rules/fuyu-reply-marker.md 里，或者有一家还没写上；关掉再打开，或在「连接状态」里点「全部重新连接」即可更新。",
    preview: "查看将写入的内容",
  },
  configDirs: {
    title: "自定义配置目录",
    hint: "按家指定 AI 代理的配置目录，优先级高于环境变量与默认家目录；统一作用于会话扫描、连接和断开、回复标记及用量读取。留空即恢复默认检测，修改后立即生效。",
    overrideCount: (count) => `已自定义 ${count} 家`,
    allDefault: "全部使用默认或环境变量路径",
    resetAll: "全部恢复默认",
    showMore: (count) => `显示其余 ${count} 家`,
    showLess: "收起未检测到的代理",
    sourceOverride: "自定义",
    sourceEnv: (envVar) => `环境变量 ${envVar}`,
    sourceDefault: "默认",
    missingBadge: "目录尚不存在",
    placeholder: (defaultPath) => `默认：${defaultPath}`,
    browse: "选择…",
    browseTitle: (name) => `选择 ${name} 的配置目录`,
    save: "保存",
    reset: "恢复默认",
    saving: "保存中…",
  },
  editorExtension: {
    title: "编辑器扩展",
    hint: "会话跑在 VS Code（或 Cursor、Windsurf 等）的终端里时，浮屿只能把编辑器窗口调到前面。装上浮屿的扩展后，点会话还会打开终端面板并切到这个会话的终端。",
    note: "扩展只处理浮屿打开的链接，不向任何地方发送数据。",
    none: "没有找到 VS Code 或基于它的编辑器。",
    installed: "已安装",
    install: "安装",
    installing: "正在安装…",
    noCli: "找不到命令行，先打开这个编辑器",
    done: (editor) => `已装进 ${editor}。已经打开的 ${editor} 窗口要重新加载（命令面板 → Reload Window）后才生效。`,
  },
  dshBridge: "DeepSeek Harness 已有自定义 cordis.patch.yml，浮屿没有直接覆盖。把下面几行加到 DSH 家目录（或 profiles/<名字>）下的 cordis.patch.yml 末尾，重启 DSH 后在它的卡片上再点一次“修复”：",
  hooksDevBuild: "开发版读的是正式版的 Agent 状态。在这里连接的是正式版：脚本放在正式版的数据目录，审批走正式版的端口，开发版关掉后照样能用。",
  hooksEnvHome: "当前家目录由环境变量 FUYU_HOME 指定，已暂停自动连接和自动更新，避免改掉平时用的浮屿的连接。在这里手动点连接、修复、重新连接或断开会改写本机各家 Agent 的全局配置，使其指向当前目录。",
  remoteResult: (host, error) => (error ? `SSH 远程 ${host}：失败，${error}` : `SSH 远程 ${host}：已完成`),
};

export const en: SettingsAgentText = {
  hooksRemoved: "Removed Fuyu's entries and scripts from the AI agent configs; restart running AI agents to finish.",
  clearing: "Clearing",
  clearStatus: "Clear status",
  sessionTitleSection: "Session title",
  sessionTitle: "Show the session title on the island",
  sessionTitleHint: "Shows the agent icon and session title where the todo goes. Titles are read from the Claude Code and Codex session files, so this works without connecting.",
  titleMode: "When to show it",
  titleModeHint: "On changes: for 4 seconds when a session starts, finishes or fails, and while it waits for your approval; otherwise the todo and the center pattern stay. While running: the whole time an agent runs, then the todo again 3 seconds after it finishes.",
  titleModeOptions: { changes: "On changes", running: "While running" },
  lightSectionTitle: "Fuyu jellyfish",
  lightSectionHint: "The jellyfish is the Fuyu mark and always sits on the collapsed bar. With Agent on, its colour and moves follow the agents' state; change its style under the jellyfish item in Island layout.",
  lightStyle: "Style",
  lightStyleHint: "How the Fuyu mark looks on the collapsed bar. Jellyfish: as tall as the rings on the bar, cream with a swim and a blink now and then; with Agent on it turns blue and paddles while running, yellow and hops while waiting for you, red and frowns when failed or possibly stopped, and green with a smile when done. Dot: a minimal dot that takes the state colour with Agent on. The status light on each row of the Agent session list follows this too.",
  lightStyleOptions: { mark: "Jellyfish", dot: "Dot" },
  lightStyleHints: { mark: "The little Fuyu jellyfish; follows the agents' state with Agent on", dot: "Minimal breathing dot" },
  jellyStyle: "Jellyfish look",
  jellyStyleHint: "Changes the jellyfish everywhere it appears: the collapsed bar, the centre pattern, the Home tab, the empty Agent page and the Today widget. The pixel looks move one square at a time and line up with screen pixels, so at 125% or 175% display scaling they come out a little smaller than the smooth one. Rest the pointer on a card to see each state. On a Mac the menu bar icon turns into pixels too; the app icon and the Windows tray icon stay the same.",
  jellyDoze: "Doze at night",
  jellyDozeHint: "Between 11 pm and 6 am, while no agent is running and none has just finished, the jellyfish on the collapsed bar closes its eyes and sleeps. It wakes as soon as a session starts running or needs you.",
  jellyStyleOptions: { vector: "Smooth", flat: "Flat", sticker: "Outlined", mono: "One colour", neon: "Neon", chunky: "Chunky", fine: "Fine" },
  jellyStyleHints: { vector: "The original rounded jellyfish", flat: "Pixels, closest to the original", sticker: "Pixels with a dark outline", mono: "Pixels in a single colour", neon: "Pixels, a glowing outline", chunky: "Pixels, the biggest squares", fine: "Pixels, the smallest squares" },
  agentPageSection: "Agent page",
  expandChildren: "Expand subagents and child sessions",
  expandChildrenHint: "Subagent lists under a session and Claude desktop child sessions start expanded. Rows you open or close yourself stay the way you left them.",
  sessionPageSection: "Session list",
  hostDisplay: "Session source",
  hostDisplayOptions: { both: "Icon and name", icon: "Icon only", name: "Name only", off: "Hidden" },
  sessionView: "Layout",
  sessionViewHint: "Pick a session layout below and see it live on the island preview; you can also switch anytime from the top-right button on the Agent page.",
  sessionViewPreview: "Session list preview",
  sessionViewHints: {
    focused: "Active cards above compact finished rows",
    split: "Fast index on the left, live console on the right",
    bento: "Urgent spotlight with two-column cards",
    projects: "Grouped by folder with aligned columns",
    minimal: "Borderless launcher rows with keyboard hints",
  },
  sessionPreviewSample: {
    waitTitle: "Approval flow check",
    runTitle: "Mac notch tab polish",
    replyTitle: "Multi-window sync review",
    doneTitle: "Architecture roadmap",
    waitPrompt: "Trim it down as suggested",
    replyText: "Prepared 3 sync options and recommend event broadcast — ready to implement option B?",
  },
  archiveMotion: "Archive animation",
  archiveMotionHint: "Slide: the session slides out to the right, then folds away. Dissolve: it turns into dust in its state's colour from left to right, then folds away. When Windows asks for less motion it goes at once.",
  archiveMotionOptions: { slide: "Slide", dissolve: "Dissolve" },
  cardEffects: "Card light effects",
  cardEffectsHint: "Sparkle band and Gradient apply in Cards and Compact; Flowing border adds an orbiting light ribbon only to sessions waiting for your approval across all three layouts, staying still under reduced motion.",
  cardEffectsOptions: { off: "Off", sparkle: "Sparkle band", gradient: "Gradient", orbit: "Flowing border" },
  hostDisplayHint: "The program a session runs in, such as Orca, Windows Terminal, VS Code or Codex. Running Claude Code sessions are recognized automatically; sessions that ended before the island started have no source.",
  hostDisplayHintMac: "The program a session runs in, such as Orca, Terminal, iTerm, VS Code or Codex. Running Claude Code sessions are recognized automatically; sessions that ended before the island started have no source.",
  sessionHours: "List sessions from the last",
  sessionHoursOption: (hours) => (hours === 1 ? "1 hour" : `${hours} hours`),
  sessionHoursHint: "This is the island's display range: only sessions active within this time are listed, and background alerts and the phone use it too. For multi-day history, install and use the Session history plugin.",
  sessionCardSection: "Session cards",
  remoteIntroTitle: "AI sessions on other computers",
  remoteIntro: "Lists Claude Code, Codex, DSH and Antigravity CLI sessions on other computers on the Agent page: for each host that is on, the island keeps an ssh connection open and reads its recent sessions every 3 seconds. Nothing is installed on the server. After Reconnect all at the bottom of Connection status, remote Claude Code can be approved on the island; the windows of remote sessions cannot be brought up.",
  remoteRequirements: "Key login only, with no password prompt: check that ssh logs in by itself in a terminal first.",
  remoteHostsSection: "Hosts",
  remoteHostsFooter: "The Hosts in ~/.ssh/config and the ones added here are listed above; at most 8 can be on.",
  remoteRefresh: "Refresh now",
  remoteRefreshing: "Refreshing…",
  remoteRefreshed: "Refreshed",
  remoteEmpty: "No hosts yet",
  remoteEmptyHint: "Add one below, or write a Host in ~/.ssh/config and come back to this page.",
  remoteFromConfig: "From ~/.ssh/config",
  remoteFetching: "Reading…",
  remoteFetchedAt: (time, sessions) => `Read at ${time} · ${sessions === 1 ? "1 session" : `${sessions} sessions`}`,
  remoteFailed: (reason) => `Failed: ${reason}`,
  remoteApprovalFailed: (reason) => `Approvals from here cannot reach the island's cards and are asked in its terminal: ${reason}`,
  remoteOpensslMissing: "openssl was not found on this computer, so approvals are asked in its terminal. Install openssl, then click Refresh now.",
  remoteHooksOutdated: "The approval hooks on this computer are outdated. Click Reconnect all in Connection status, then restart the sessions there.",
  remoteClockOff: "The clock on this computer is more than 5 minutes off from yours, so approvals are asked in its terminal. They come back once both clocks are set right.",
  remoteRemove: (name) => `Remove ${name}`,
  remoteAdd: "Add host",
  remoteAddHint: "Kept in the island's own settings; ~/.ssh/config is not changed. For jump hosts or a particular key, ~/.ssh/config is the better place.",
  remoteName: "Name",
  remoteNamePlaceholder: "The address when left empty",
  remoteUser: "User",
  remoteUserPlaceholder: "Your local user name when left empty",
  remoteHost: "Address",
  remoteHostPlaceholder: "e.g. 192.168.1.20 or dev.example.com",
  remotePort: "Port",
  remoteSave: "Add",
  remoteCancel: "Cancel",
  hooks: {
    summaryFix: (count, names) => `${count === 1 ? "1 agent has" : `${count} agents have`} outdated connections: ${names}. Repair and restart them so newer features such as "waiting for you" work.`,
    summaryScripts: "Fuyu's connection scripts are outdated, so the status light may be off.",
    summaryMissing: "No agent is connected yet, so the status light and session titles stay off.",
    fixAll: "Repair all",
    installAll: "Connect all",
    working: "Working",
    install: "Connect",
    fix: "Repair",
    connected: "Connected",
    connectedTitle: "Connections are up to date",
    failed: (name, error) => `${name} was not set up: ${error}`,
    done: (names) => `Updated the connection for ${names}. Restart to apply.`,
    menu: (name) => `More for ${name}`,
    menuInstall: "Connect",
    menuReinstall: "Reconnect",
    turnOff: (name) => `Turn off ${name}?`,
    turnOffKeep: "Turn off",
    turnOffRemove: "Turn off and disconnect",
    tips: {
      codex: "One more step, in Codex: reopen it and choose “Trust all and continue” when it shows “Hooks need review”. If it doesn't, type /hooks, press Enter, then T. If the list has hooks you don't know, choose “Review hooks” first. Until then Fuyu gets no status or approvals from Codex.",
      dsh: "If the DSH home already has its own cordis.patch.yml, it is left alone and you get the lines to add.",
      trae: "Set TRAE to auto-run so Allow on the island runs the step right away.",
      traeCn: "Set TRAE CN to auto-run so Allow on the island runs the step right away.",
      doubao: "Reads the current conversation from the Doubao desktop window title and focuses it on click (ignores browser tabs).",
      hermes: "Reads local Hermes sessions from state.db and profiles/*/state.db.",
    },
    optionsSection: "Connection settings",
    autoInstall: "Connect new agents automatically",
    autoInstallHint: "When a supported agent is installed, connect it and say so on the island. Only on a computer that already has connected agents, and never for agents switched off.",
    autoUpdate: "Update outdated connections",
    autoUpdateHint: "After Fuyu updates, connected agents move to the new version.",
    reinstallAll: "Reconnect all",
    reinstallAllHint: "Agent by agent, including the SSH remote hosts; one failing does not stop the rest.",
    reinstallAllButton: "Reconnect all",
    reinstalledAll: "Reconnected all agents; restart the agents you use to apply. If Codex then shows “Hooks need review”, choose “Trust all and continue”.",
    listJoin: ", ",
    removeAll: "Disconnect all",
    removeAllHint: "Takes Fuyu's entries and scripts out of every agent's config; running agents pick it up after a restart.",
    removeAllButton: "Disconnect all",
  },
  agentsSection: "Agents connected",
  agentsConnectedCount: (connected) => `${connected} connected`,
  moreAgents: (count) => `${count} more supported agents`,
  showAgentsHint: "Agents switched off are left out of the Agent page and the island's running count; turning one off can also disconnect it.",
  hookBadgeOutdated: "Connection outdated",
  hookBadgeNotInstalled: "Not connected",
  hookBadgeDisabled: (agent) => `Turned off in ${agent}`,
  notDetectedBadge: "Not detected",
  sessionOnlyBadge: "Session log",
  externalBadge: "External",
  hideFinished: "Only sessions in progress",
  hideFinishedHint: "Hide finished and failed sessions; keep running, waiting and possibly stalled ones.",
  hideClosed: "Hide sessions that have quit",
  hideClosedHint: "Sessions whose Claude Code or Codex has quit are no longer listed, even when the SessionEnd hook did not run: told by whether the process still runs, for Claude Code sessions on remote computers too.",
  orcaSessions: "List other sessions from Orca",
  orcaSessionsHint: "Also show agent sessions open in Orca that Fuyu does not list yet, such as agents that are not connected or not supported. Click one to jump to its chat or terminal in Orca. Read only: nothing in Orca is changed, and nothing runs while Orca is closed.",
  showElapsed: "Show how long it has run",
  showElapsedHint: "A session in progress shows how long it has been running, updated every second; a finished one shows how long its last turn took. Counted from the latest prompt.",
  showModel: "Show the model and effort",
  showActivity: "Show the latest prompt and the tool in use",
  showActivityHint: "Sessions in progress show your latest prompt above the reply and, while running, the tool they are calling (a Bash command, the file being edited).",
  cost: {
    title: "Spend estimate and budget",
    hint: "Worked out like ccusage: the tokens in this computer's Claude Code and Codex logs times each model's price, with cache writes and reads priced on their own. It is an estimate, not a bill; on a subscription it tells you roughly what the same use would cost at API prices.",
    spentTitle: "Spent so far",
    spent: ({ today, week, fiveHour }) => `About ${today} today · ${week} this week · ${fiveHour} in this 5-hour window`,
    reading: "Reading…",
    unavailable: "Unavailable",
    unpriced: (models) => `No price for these models, so they are left out: ${models}`,
    prices: (date) => `Prices updated from LiteLLM on ${date}.`,
    builtInPrices: "Using the built-in price table; it updates itself once a day when online.",
    daily: "Daily budget",
    dailyHint: "Alert once on the island when today's spend goes over; 0 turns it off",
    weekly: "Weekly budget",
    weeklyHint: "Counted from Monday midnight; alert once when it goes over; 0 turns it off",
    unit: "USD",
    breakdownLabel: "Spend breakdown",
    tabs: { overview: "Overview", project: "By project", model: "By model" },
    periodLabel: "Spend period",
    periods: { day: "Today", week: "This week" },
    emptyDay: "No spend recorded today",
    emptyWeek: "No spend recorded this week",
    noProject: "No project",
    otherItems: (count) => `${count} more`,
    providerClaude: "Claude Code",
    providerCodex: "Codex",
    relayTitle: "Relay balance",
    relayOpen: "Enter a relay key (skip this if you do not use one)",
    relayHint: "Once a key is saved, the balance shows with the usage at the top of the agent page. Keys are kept in the system credential store (Keychain), never in the settings file.",
    keyLabel: (name) => `${name} API key`,
    urlLabel: (name) => `${name} address`,
    refreshLabel: (name) => `${name} refresh token (optional)`,
    saved: "Saved",
    notSaved: "Not set",
    savedPlaceholder: "Saved; paste a new one to replace it",
    emptyPlaceholder: "Paste the API key",
    refreshPlaceholder: "Optional: refresh token (auto-refresh on 401)",
    refreshSavedPlaceholder: "Refresh token saved; paste a new one to replace it",
    save: "Save",
    clear: "Clear",
  },
  usagePageTitle: "Usage on the agent page",
  usagePageHint: "Follows the agents turned on for this computer: each one whose usage can be read gets a row. New agents show by default; click an icon or a chip below to hide that agent, or a window chip to hide that column; right-clicking the usage row on the island opens the same menu. Claude Code is read from the limits it hands its status line with every reply (set up when you connect it; your own status line still shows), with Claude Code itself asked for the usage when you only use the desktop app or after a long gap, plus its own cached reading and the claude-hud snapshot if you use it, Codex from its session logs, and the rest the same way as the usage rings; WorkBuddy and DeepSeek Harness have no percentages, so their credits and balance are shown, and the GLM and Kimi plans need a key set under the usage rings.",
  usagePreview: "Usage preview",
  usageShowTitle: "Which agents and windows",
  usageShowHint: "Layout, style and reset time are set here too; the island below shows each change at once, and options a layout does not use are hidden.",
  usageReading: "Reading usage…",
  usageNone: "None of the agents turned on for this computer has usage to read yet",
  usageNoRead: (names) => `No usage to read right now (signed out, no data or out of date), so not shown: ${names.join(", ")}`,
  claudeGap: {
    line: (reason) => `Claude Code: ${reason}`,
    reasons: {
      signIn: "the command line is not signed in to a Claude plan. Run the command below in a terminal and the usage comes back here on its own; the Claude desktop app's sign-in can't be shared. If the command isn't found, install the Claude Code command line first",
      offline: "can't reach Anthropic, because the network is down or the proxy isn't working; it tries again once you are back online",
      failed: "couldn't read the usage this time; trying again later",
      expired: "the last reading is past its reset time; one reply from Claude Code in a terminal updates it",
      noData: "no usage data yet. One reply from Claude Code in a terminal brings it in, or turn on \"check once when usage goes stale\" under the usage rings",
    },
    copy: "Copy command",
    copied: "Copied",
    copyFailed: "Couldn't copy",
    recheck: "Check again",
    checking: "Checking…",
    wait: (seconds) => `Try again in ${seconds > 60 ? `${Math.ceil(seconds / 60)} min` : `${seconds} s`}`,
  },
  usagePlanTag: "plan",
  usageCreditTag: "credits",
  usageProviders: "Show usage for",
  usageWindows: "Usage windows",
  usageWindowOptions: { fiveHour: "5 hours", sevenDay: "7 days", models: "Other limits" },
  usageTightest: "Only the tightest",
  usageReset: "Reset time",
  usageResetOptions: { tightest: "Tightest only", each: "For each", off: "Hidden" },
  usageStyle: "Usage style",
  usageStyleOptions: { number: "Numbers", bar: "Bars", ring: "Rings" },
  usageShow: "Show as",
  usageShowOptions: { used: "Used", remaining: "Remaining" },
  usageRingStyle: "Ring style",
  usageRingStyleOptions: { dualArc: "Dual arc", multiArc: "Multi-arc", concentric: "Concentric", withNumber: "Ring + %", hoverExpand: "Hover expand", dockTray: "Dock tray" },
  usageLayout: "Layout",
  usageLayoutHints: { strip: "Frameless hairline strip, ultra-clean", chips: "One per agent, tightest only", rings: "Icon inside compact rings, ultra-tight", tiles: "Big numbers at a glance", lead: "Only the tightest stands out", ruler: "All on one scale", table: "Every window listed" },
  emptyStyle: "When there are no sessions",
  emptyStyleHint: "What the agent page shows when it has no sessions to list.",
  emptyStyleOptions: { sleep: "Sleeping jellyfish", standby: "Standby", recent: "Last session", quota: "Big usage rings", tide: "Today's tide", minimal: "Minimal waterline" },
  emptyStyleHints: {
    sleep: "The quietest company",
    standby: "Which agents are connected, so a missing one stands out",
    recent: "When filters hide every session, offers to show the finished ones",
    quota: "Puts the usage front and centre while nothing runs",
    tide: "When agents ran today",
    minimal: "Just one line",
  },
  emptyGroup: "With no sessions",
  emptyUse: "Use this",
  emptyInUse: "In use",
  emptyPrevious: "Previous look",
  emptyNext: "Next look",
  alerts: {
    title: "Pop-up alerts",
    hint: "A collapsed island opens the Agent page by itself. Not while the session's window is in front, game mode keeps the island quiet, or you are using the open island.",
    started: "When a session starts",
    startedOptions: { everyTurn: "Every turn", newSession: "New sessions only", off: "Off" },
    completed: "When a session finishes",
    failed: "When a session fails",
    waiting: "When it waits for your approval or answer",
    seconds: "Stays open for",
    secondsValue: (seconds) => `${seconds} s`,
    remind: "Remind again",
    remindDescription: "If a session is still waiting for your approval or answer this long, pop up and sound once more; once per wait",
    remindValue: (seconds) => (seconds === 0 ? "Never" : seconds < 60 ? `after ${seconds} s` : `after ${seconds / 60} min`),
    quotaSectionTitle: "Quota",
    quota: "Usage alert",
    quotaDescription: "When Claude's or Codex's 5-hour or 7-day usage reaches this level, say so once on the collapsed island, and again when it resets",
    quotaValue: (percent) => (percent === 0 ? "Off" : `at ${percent}%`),
  },
  push: {
    title: "Phone push",
    enabled: "Push to your phone",
    enabledHint: "When an agent needs you, finishes or fails, push it to your phone: Bark on an iPhone, or cc-connect's bot on Telegram, Discord or Feishu",
    channel: "Channel",
    channels: { bark: "Bark", ccConnect: "cc-connect bot" },
    ccConnect: {
      thisComputer: "This computer",
      hostHint: "Push the sessions on this computer",
      projectTitle: "Project",
      project: (name, agent) => `${name} · ${agent}`,
      picked: (count) => `${count} picked`,
      projectHint: "Bots of several projects can be picked; takeover commands go only with a project of the session's agent",
      noProjects: "No project has chats yet: send a bot a message from your phone, then refresh.",
      noChats: "This project has no chats yet: send its bot a message from your phone, then refresh.",
      off: "The cc-connect phone link is off",
      offHint: "Turn on the \"cc-connect phone link\" group further down this page first.",
      refresh: "Refresh",
      reading: "Reading over SSH…",
      notRunning: "cc-connect is not running, so pushes will not go out",
      program: "cc-connect program",
      notFound: "cc-connect was not found",
      notFoundHint: "Pick this computer under cc-connect phone link below and enter its path there, or push with this computer's bots instead",
      viaLocal: "Push with this computer's bots",
      viaLocalHint: "The push arrives, without takeover commands: this computer's cc-connect cannot resume a session that lives on another",
      testBody: "🔔 Fuyu: cc-connect push is set up",
    },
    server: "Server",
    serverHint: "Leave empty for Bark's own server; for a self-hosted bark-server, enter its address",
    key: "Device key",
    keyHint: "Copy the push URL in Bark and paste it here, or just the letters and digits in it",
    keyIsSaved: "Saved in Windows Credential Manager",
    keyIsSavedMac: "Saved in the Keychain",
    keyPlaceholder: "https://api.day.app/xxxxxxxx",
    saveKey: "Save",
    clearKey: "Clear",
    keySaved: "Device key saved.",
    keyCleared: "Device key cleared.",
    events: { waiting: "When it waits for you", completed: "When a turn finishes", failed: "When it fails" },
    away: "When to push",
    awayHint: "At once when the screen is locked; otherwise after this long without keyboard or mouse. What you looked at on the computer before leaving is not pushed, so the phone stays quiet while you sit there",
    awayValue: (minutes) => (minutes === 0 ? "Always" : `After ${minutes} min away`),
    test: "Send a test",
    testAction: "Send",
    testTitle: "Fuyu",
    testBody: "Bark push is set up",
    testSent: "Sent; check your phone.",
    hint: "Bark's own server is run by Bark; host bark-server yourself if that matters to you.",
    ccConnectHint: "A long question, plan or reply is cut. Each computer's sessions are sent by that computer's bots; a project of the session's agent also gets the /cd and /switch commands that take it over on the phone.",
    note: "A push only says which session and what happened, never commands, replies or code.",
    titleOnly: "Titles only",
    titleOnlyHint: "Session notices sent to chats carry only the title and state, with no reply, question or running command; phone takeover commands are still attached. When off, keys and email addresses are masked before sending.",
    ccConnectNote: "A push says what the agent asks and goes through Telegram's, Discord's or Feishu's servers.",
  },
  approval: {
    title: "Approve on the island",
    onIsland: "Allow or deny agent actions on the island",
    whenInFront: "Also while the terminal is in front",
    whenInFrontHint: "Off, a request from a session whose terminal or editor window is in front is approved in that terminal.",
    hint: "When Claude Code or Codex wants to run a command or change a file, a card on the island lets you allow, deny or hand it back to the terminal (Ctrl+Alt+Y / N / E). The terminal shows no prompt while the card is up; after 2 minutes, or while game mode keeps the island quiet, it goes back to the terminal. Connect the agent in Connection status first. Codex needs one more step: reopen it and choose “Trust all and continue” when it shows “Hooks need review”. Actions auto mode approves by itself don't show up. Cursor does not intercept commands; its own run mode decides whether to ask, and the island only shows status and sessions. In TRAE / TRAE CN, set tools to Auto Run so allowing on the island runs them without a second prompt in TRAE (handing back still asks in TRAE). Antigravity has no approval interface, so Fuyu itself doesn't stop its commands on the island and only shows its status and sessions; install the Antigravity island approval experimental plugin to approve them here.",
    hintMac: "When Claude Code or Codex wants to run a command or change a file, a card on the island lets you allow, deny or hand it back to the terminal (⌃⌥Y / N / E). The terminal shows no prompt while the card is up; after 2 minutes, or while game mode keeps the island quiet, it goes back to the terminal. Connect the agent in Connection status first. Codex needs one more step: reopen it and choose “Trust all and continue” when it shows “Hooks need review”. Actions auto mode approves by itself don't show up. Cursor does not intercept commands; its own run mode decides whether to ask, and the island only shows status and sessions. In TRAE / TRAE CN, set tools to Auto Run so allowing on the island runs them without a second prompt in TRAE (handing back still asks in TRAE). Antigravity has no approval interface, so Fuyu itself doesn't stop its commands on the island and only shows its status and sessions; install the Antigravity island approval experimental plugin to approve them here.",
  },
  askCallers: {
    title: "Agents that may ask you",
    hint: "Agents ask you questions on the island through MCP's ask_user. These are the agents and folders you chose Always allow for; after you revoke one, its next question asks for your permission first.",
    anyFolder: "Any folder",
    revoke: "Revoke",
  },
  approvalGrants: {
    title: "Plugins allowed to decide approvals",
    hint: "These plugins can decide agent approval requests through approvals/v1. Revoking takes effect immediately and stops the plugin from allowing or denying commands.",
    denyOnly: "Deny only",
    allowAndDeny: "Allow and deny",
    allowSessionAndDeny: "Allow, allow for session and deny",
    revokeUnsaved: "Taken back, but it could not be saved and may return after Fuyu restarts. Check disk space and permissions, then take it back again.",
    revoke: "Revoke",
  },
  filters: {
    title: "Hide sessions",
    hint: "Sessions matching any rule do not show on the island at all: not on the Agent page, in the session count or the collapsed title, nor in alerts and sounds. A folder rule hides its subfolders too and takes * for any characters, so */agy-title-* hides script sessions that get a new temp folder each run; a text rule matches the session's title (its first prompt when it has none) or latest prompt, ignoring case.",
    kinds: { folder: "In folder", prompt: "Title or prompt contains" },
    kindLabel: "Rule type",
    add: "Add a rule",
    addButton: "Add",
    folderPlaceholder: "e.g. E:\\Projects\\scratch or */agy-title-*",
    promptPlaceholder: "e.g. /loop",
    remove: (value) => `Remove the rule \"${value}\"`,
  },
  silentLaunch: {
    title: "Silent launch",
    hint: "For one-off agents that scripts and plugins start in the background (such as agy -p, claude -p or codex exec): start them with the environment variable FUYU_AGENT_STATUS=off and Fuyu skips them, so the session raises no alert, plays no sound and lights no status light. Agents that report sessions only once connected, like Antigravity, stay off the list entirely; Fuyu still reads Claude Code and Codex sessions from their session files, so add a hide rule above to keep those off the list too. It applies to processes started from then on.",
    shellLabel: "Syntax",
    shells: { sh: "bash / zsh", powershell: "PowerShell", node: "Node.js" },
    copy: "Copy",
    copied: "Copied",
  },
  keepAwake: {
    title: "Keep awake",
    footer: "Sleep returns as usual once agents finish, the phone disconnects, or Fuyu exits. You can also toggle or set a timed lock from the top of the Agent page on the island.",
    autoToggle: "Keep computer awake while an agent is running",
    autoHint: "Prevents system sleep while any AI agent is running, waiting for your reply, or waiting for approval (the screen can still turn off), and releases automatically once idle.",
    scopeTitle: "When to keep awake",
    scopeHint: "By default, only keeps the computer awake when a phone is connected and an agent is running. Switch to whenever an agent is running to apply without a phone.",
    scopeOptions: { mobileConnected: "Phone connected & agent running", always: "Whenever an agent runs" },
    batteryToggle: "Also keep awake on battery",
    batteryHint: "Off by default so a laptop running on battery can still sleep instead of draining power.",
    displayToggle: "Also keep display awake",
    displayHint: "By default the display may still turn off while the system stays awake; turn this on to prevent display sleep too.",
    manualTitle: "Manual timed lock",
  },
  mobileNewSession: {
    title: "Start sessions from phone",
    hint: "Off by default. A phone can start a new AI session in the background only after you turn this on here and pick the phones, folders and agents explicitly. Phones cannot type arbitrary paths or choose permission-bypass modes.",
    enableToggle: "Allow phones to start new AI sessions on this computer",
    enableWarning: "Applies only to the phones and folders checked below; every launch is logged and shown on the island. Unchecking or unpairing a phone stops running sessions started by it right away.",
    confirmEnableTitle: "Allow phones to start new AI sessions?",
    confirmEnableBody: "Checked phones will be able to launch the chosen agent in the folders below and send the first message for you. The agent can read and edit files or run commands in those folders (subject to the permission limit; note that commands already allowed in ~/.claude/settings.json or the folder's .claude/settings*.json and configured hooks still take effect without prompting again). If a phone is lost, turn this off or unpair it right away.",
    confirmEnableAction: "Turn on",
    confirmDisableTitle: "Turn off starting sessions from phones?",
    confirmDisableStopRunning: (count) => `Also stop phone-started sessions still running (${count})`,
    confirmDisableAction: "Turn off",
    cancel: "Cancel",
    permissionCapTitle: "Highest permission level",
    permissionCapHint: "Defaults to asking every step (and read-only plan mode). Raising this to Auto-accept edits lets phone-started sessions edit, delete and move files inside the project folder without asking. Note: commands already allowed in global or folder Claude settings and configured hooks still run without prompting again.",
    permissionCapAcceptEditsWarn: "Caution: Auto-accept edits allows edits, deletions and moves inside the project folder without asking.",
    permissionCapOptions: { default: "Ask every step", acceptEdits: "Auto-accept edits" },
    devicesTitle: "Allowed phones",
    devicesEmpty: "No paired phones yet. Pair a phone in Plugins → Phone remote first; newly paired phones are never allowed automatically.",
    agentsTitle: "Allowed agents",
    agentInstalled: "Installed",
    agentNotInstalled: "CLI not found",
    dirsTitle: (count) => `Allowed folders (${count}/20)`,
    dirsTrustNote: "Only allow project folders you trust. Home, root, system, Fuyu data and agent config folders are blocked, and folders must first be opened and trusted in Claude Code on this computer.",
    dirsEmpty: "No folders allowed yet.",
    addDirButton: "Add folder…",
    addDirTitle: "Choose a folder phones may start sessions in",
    allowDir: "Allow",
    removeDir: "Remove",
    removeDirAria: (name) => `Remove folder ${name}`,
    recentDirsTitle: "Recent session folders",
    dirForbidden: "Protected location, cannot be allowed",
    dirUntrusted: "Open and trust in Claude Code on this computer first",
    logsTitle: "Recent sessions started from phones",
    logsEmpty: "No records yet.",
    clearLogs: "Clear log",
    logStarted: "Started",
    logPending: "Starting",
    logDenied: (code) => `Blocked (${code})`,
  },
  replyMarker: {
    title: "Reply status marker",
    toggle: "Have the agents mark what they wait for at the end of each reply (recommended)",
    hint: "When on, the island appends a section to the end of each AI agent's global prompt file (CLAUDE.md for Claude Code, AGENTS.md for Codex, opencode and DeepSeek Harness, GEMINI.md for Antigravity, CODEBUDDY.md for WorkBuddy and CodeBuddy, AGENTS.md for Qoder, QWEN.md for Qwen Code, ~/.kimi-code/AGENTS.md for Kimi Code, ~/.copilot/copilot-instructions.md for GitHub Copilot CLI, ~/.factory/AGENTS.md for Droid, ~/.pi/agent/AGENTS.md for pi; only that section changes, the rest of the file stays as it is), asking the agent to end every reply with one symbol on its own line: ↩ your turn, ⋯ waiting on a background task it started, ✓ done. The island uses it to tell \"your turn\" from \"done\": on the Agent page, the session ring, and in alerts and sounds (your turn pops up as waiting for you, with the question sound; waiting on a background task neither pops up nor sounds). The line shows in the replies. When a file is a link, the section goes into the file it points to, and agents sharing one file get one section. Computers switched on under SSH remote get it too. It applies to sessions started from then on.",
    note: "Turning this on adds a section to the end of the files below; turning it off removes it.",
    legendTurn: "Your turn",
    legendTurnHint: "Pop-up alert · question sound",
    legendBg: "Background task",
    legendBgHint: "Stays running · quiet",
    legendDone: "Finished",
    legendDoneHint: "Marked done · done alert",
    filesTitle: "Written into these files",
    fileInstalled: "Written",
    fileOutdated: "Outdated",
    filePending: "Not written",
    fileError: "Error",
    fileGone: "The place this file points to is gone",
    linked: (target) => `written in ${target}`,
    noFiles: "None of these AI agents was found on this computer.",
    outdated: "The instruction is an older version, still in the old rules file rules/fuyu-reply-marker.md, or missing for one of the agents; switch off and on again, or click Reconnect all in Connection status, to update it.",
    preview: "See what will be written",
  },
  configDirs: {
    title: "Custom config folders",
    hint: "Override the config folder for each AI agent. Overrides take priority over environment variables and default locations, applying across session scanning, connecting, reply markers, and usage tracking. Leave blank to restore automatic detection; changes take effect immediately.",
    overrideCount: (count) => `${count} custom ${count === 1 ? "folder" : "folders"}`,
    allDefault: "All agents use default or environment paths",
    resetAll: "Reset all",
    showMore: (count) => `Show ${count} more`,
    showLess: "Hide undetected agents",
    sourceOverride: "Custom",
    sourceEnv: (envVar) => `Env ${envVar}`,
    sourceDefault: "Default",
    missingBadge: "Folder not found",
    placeholder: (defaultPath) => `Default: ${defaultPath}`,
    browse: "Browse…",
    browseTitle: (name) => `Choose config folder for ${name}`,
    save: "Save",
    reset: "Reset",
    saving: "Saving…",
  },
  editorExtension: {
    title: "Editor extension",
    hint: "When a session runs in a terminal inside VS Code (or Cursor, Windsurf and the like), the island can only bring the editor window forward. With the island's extension installed, clicking the session also opens the terminal panel and switches to that session's terminal.",
    note: "The extension only handles links the island opens and sends nothing anywhere.",
    none: "No VS Code or editor built on it was found.",
    installed: "Installed",
    install: "Install",
    installing: "Installing…",
    noCli: "Command line not found; open this editor first",
    done: (editor) => `Installed in ${editor}. ${editor} windows already open need a reload (Command Palette → Reload Window) first.`,
  },
  dshBridge: "DeepSeek Harness already has a custom cordis.patch.yml, so Fuyu kept it as is. Add these lines to the end of cordis.patch.yml in the DSH home (or under profiles/<name>), restart DSH, then click Repair on its card again:",
  hooksDevBuild: "The development build reads the installed Fuyu's agent status. Agents connected here are connected to the installed Fuyu: the scripts go to its data folder and approvals go to its port, so they keep working after the development build closes.",
  hooksEnvHome: "The home folder is set by the FUYU_HOME environment variable, so automatic connecting and updates are paused to avoid changing your regular Fuyu's connections. Clicking Connect, Repair, Reconnect or Disconnect here rewrites this machine's global agent configs to point to this folder.",
  remoteResult: (host, error) => (error ? `SSH remote ${host}: failed, ${error}` : `SSH remote ${host}: done`),
};
