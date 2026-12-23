export type PluginMarketSort = "recommended" | "newest" | "recent";
export type BuiltinMigrationStatusKind = "ready" | "preparing" | "invalid" | "rolledBack" | "waiting";
export type PluginMarketScope = "curated" | "all";
export type PluginMarketSurface = "island" | "desktop-widget" | "actions";
export type PluginMarketDetailTab = "readme" | "changelog" | "versions";
export type PluginCapabilityKind = "replaces" | "reads" | "controls" | "network" | "runPrograms" | "files" | "nodeSensitive" | "nodeApis";
export type PluginAbility =
  | "app" | "clipboard" | "paste" | "todos" | "editTodos" | "calendar" | "media" | "playback" | "agents" | "transcripts" | "promptAgents" | "agentTools" | "accounts" | "fileShelf"
  | "approvals" | "decideApprovals" | "submitApprovals" | "systemState" | "volume" | "brightness" | "keepAwake" | "apps" | "pointerRegion" | "pointerGlobal" | "windows" | "arrangeWindows" | "radios" | "typing" | "mcpServers" | "screenCapture" | "ocr" | "dragFiles" | "biometrics" | "islandSurfaceElevated" | "islandSurfaceForceReveal" | "islandSurfaceUrgentPage" | "islandSurfaceStatus";

export type SettingsPluginMarketText = {
  count: (count: number) => string;
  indexUpdated: (time: string) => string;
  cachedAt: (time: string) => string;
  installedLink: (count: number) => string;
  refresh: string;
  refreshing: string;
  installFromFile: string;
  search: string;
  clearSearch: string;
  categoriesLabel: string;
  allCategories: string;
  surfacesLabel: string;
  surfaces: Record<PluginMarketSurface, string>;
  surfaceHint: Record<PluginMarketSurface, string>;
  scopeLabel: string;
  scope: Record<PluginMarketScope, string>;
  scopeHint: Record<PluginMarketScope, string>;
  sortLabel: string;
  sort: Record<PluginMarketSort, string>;
  categories: Record<string, string>;
  sections: {
    updates: (count: number) => string;
    results: (count: number) => string;
    count: (count: number) => string;
    fresh: string;
    installed: (count: number) => string;
    showInstalled: string;
    hideInstalled: string;
    allInstalled: string;
    moreInAll: (count: number) => string;
    showAll: string;
    emptyCuratedCategory: string;
    emptyDesktopWidgets: string;
    desktopWidgetsBanner: string;
    openDesktopWidgetsSettings: string;
    weeklyNew: {
      heading: string;
      installed: string;
      staged: string;
      stagedByKind: Record<BuiltinMigrationStatusKind, string>;
      update: string;
      openTitle: (name: string) => string;
    };
  };
  updateAll: {
    all: string;
    some: (count: number) => string;
    running: (done: number, total: number) => string;
    skipped: string;
    failed: (count: number) => string;
  };
  trustLine: string;
  downloadSource: (name: string, time: string) => string;
  settingsSearch: { heading: string; installed: string; open: (name: string) => string };
  loading: string;
  loadingFirst: string;
  offline: { title: string; body: string; openPlugins: string };
  error: { cachedTitle: string; cachedBody: (time: string | null) => string; retry: string; title: string; body: string };
  emptyIndex: { title: string; body: string };
  noResult: { title: (query: string) => string; body: string; fromFile: string; buildOwn: string };
  card: {
    originTag: (name: string) => string;
    sourceMismatch: (name: string) => string;
    officialSource: string;
    officialTitle: string;
    officialPublisher: string;
    isNew: string;
    isNewTitle: string;
    recentUpdate: (version: string) => string;
    recentUpdateTitle: string;
    fresh: string;
    freshTag: string;
    freshTagTitle: string;
    noDescription: string;
    revoked: string;
    network: string;
    noNetwork: string;
    install: string;
    update: (version: string) => string;
    installed: string;
    stagedBadge: string;
    stagedBadges: Record<BuiltinMigrationStatusKind, string>;
    stagedMigration: (builtinName: string, kind?: BuiltinMigrationStatusKind) => string;
    manage: string;
    manageBuiltinTitle: (builtinName: string) => string;
    openOnIsland: string;
    openOnIslandTitle: (name: string) => string;
    desktopWidgetTag: string;
    hybridWidgetTag: string;
    addToDesktop: string;
    addedToDesktop: string;
    addToDesktopTitle: (name: string) => string;
    curationTier: { recommended: string; verified: string };
    installs: (formatted: string) => string;
    shotCount: (count: number) => string;
    needsFuyu: (range: string) => string;
    needsNewerFuyu: string;
    goUpdate: string;
    platform: string;
    unavailable: string;
    review: string;
    updateLine: (from: string, to: string) => string;
    urgent: string;
  };
  detail: {
    teamSourceTag: (name: string) => string;
    loading: string;
    tabsLabel: string;
    tabs: Record<PluginMarketDetailTab, string>;
    noReadme: string;
    noChangelog: string;
    noVersions: string;
    reviewed: string;
    urgent: string;
    current: string;
    info: { version: string; size: string; updated: string; requires: string; enhances: string; platforms: string; license: string; installs: string };
    requiresFuyu: (range: string) => string;
    official: string;
    community: string;
    curated: string;
    stagedMigrationBody: (builtinName: string, kind?: BuiltinMigrationStatusKind) => string;
    reviewHeading: { recommended: string; verified: string };
    reviewedByLine: (reviewer: string, date: string | null) => string;
    likes: (count: number) => string;
    links: { repository: string; homepage: string; bugs: string; funding: string };
    commands: string;
    screenshots: string;
    zoomShot: (index: number, total: number) => string;
    viewer: { label: string; prev: string; next: string; close: string; position: (index: number, total: number) => string };
    platforms: Record<string, string>;
    close: string;
    beta: { label: string; hint: string; available: (version: string) => string; subscribedNone: string; failed: string; tag: string };
    try: { open: string; openTitle: string; title: string; loading: string; opened: string; none: string; close: string; note: string; theme: { dark: string; light: string }; frameTitle: (name: string) => string };
  };
  capabilities: {
    heading: string;
    titles: Record<PluginCapabilityKind, string>;
    abilities: Record<PluginAbility, string>;
    moduleHint: (list: string) => string;
    note: string;
  };
  confirm: {
    teamSourceLine: (name: string) => string;
    teamSourceTitle: (name: string) => string;
    teamSourceBody: string;
    switchedFrom: (name: string) => string;
    install: (name: string) => string;
    update: (name: string, version: string) => string;
    file: (name: string) => string;
    official: string;
    localFile: string;
    firstTitle: (publisher: string) => string;
    firstBody: string;
    freshInstall: string;
    freshUpdate: string;
    revocationsUnchecked: string;
    revocationsUncheckedMany: string;
    keyTitle: string;
    keyBody: string;
    signerChangedTitle: string;
    signerChangedBody: string;
    fileTitle: string;
    fileBody: (fileName: string) => string;
    fileBodyUnknown: string;
    fileMismatchTitle: string;
    fileMismatchBody: (fileName: string) => string;
    fileMismatchBodyUnknown: string;
    fileVerifiedMarketTitle: string;
    fileVerifiedMarketBody: (keyId: string) => string;
    fileVerifiedAuthorTitle: string;
    fileVerifiedAuthorBody: (keyId: string) => string;
    fileOfficialBlockedTitle: string;
    fileOfficialBlockedNoIndex: string;
    fileOfficialBlockedRevocationsMissing: string;
    fileOfficialBlockedRevocationsStale: string;
    fileOfficialBlockedMissing: string;
    fileOfficialBlockedMismatch: string;
    fileRevokedTitle: string;
    fileRevokedBody: string;
    fileRevokedBodyWithReason: (reason: string) => string;
    manualOff: string;
    manualOn: string;
    facts: { version: string; sha256: string; size: string; published: string };
    versionChange: (from: string, to: string) => string;
    notes: { title: string; loading: string; none: string };
    progress: {
      label: string;
      download: (received: string, total: string | null) => string;
      dependency: (name: string, step: number, steps: number) => string;
      install: string;
      start: string;
    };
    requiredPluginsTitle: string;
    requiredPluginsBody: string;
    fileRequiredPluginsTitle: string;
    fileRequiredPluginsBody: string;
    securityNote: string;
    cancel: string;
    notNow: string;
    confirmInstall: string;
    confirmTrust: string;
    confirmUpdate: string;
    confirmKey: string;
    confirmFile: string;
    installing: string;
    restricted: {
      title: string;
      body: string;
      disabledHeading: string;
      kinds: Record<"replaces" | "provides" | "permissions" | "windows" | "binaries" | "secrets" | "hostApis" | "nodeApis", string>;
      trustToggle: string;
      trustHint: string;
      confirmTrustInstall: string;
    };
  };
  sources: {
    title: string;
    intro: string;
    official: string;
    status: { ok: string; error: string; pending: string };
    count: (count: number) => string;
    updated: (time: string) => string;
    refresh: string;
    refreshing: string;
    remove: string;
    removing: string;
    removeTitle: (name: string) => string;
    removeBody: string;
    removeKeep: (count: number) => string;
    removeConfirm: string;
    cancel: string;
    close: string;
    add: string;
    ignoredOfficial: (names: string) => string;
    ignoredConflict: (name: string, others: string) => string;
    form: {
      title: string;
      name: string;
      namePlaceholder: string;
      indexUrl: string;
      indexKey: string;
      indexKeyHint: string;
      revokedUrl: string;
      revocationKey: string;
      optional: string;
      next: string;
      back: string;
    };
    confirm: {
      title: string;
      fingerprint: string;
      warning: string;
      check: string;
      add: string;
      adding: string;
    };
    errors: Record<"source-insecure" | "source-untrusted" | "source-duplicate" | "source-unconfirmed" | "bad-signature" | "bad-trust" | "invalid" | "network" | "bad-params", string>;
    reasons: Record<string, string>;
  };
  bundles: {
    heading: string;
    hint: string;
    count: (count: number) => string;
    owned: (owned: number, total: number) => string;
    installAll: string;
    installRest: (count: number) => string;
    installUsable: (count: number) => string;
    done: string;
    doneUsable: string;
    title: (name: string) => string;
    titleMany: (count: number) => string;
    willInstall: string;
    disabled: string;
    warned: string;
    failed: string;
    outside: (publishers: string) => string;
    fresh: string;
    note: string;
    confirm: (count: number) => string;
    installedResult: (count: number) => string;
    retry: string;
    close: string;
  };
  actions: {
    chip: string;
    hint: string;
    count: (count: number) => string;
    empty: string;
    noMatch: string;
    official: string;
    by: (github: string) => string;
    installed: string;
    other: string;
    off: string;
    revoked: string;
    blocked: string;
    update: (version: string) => string;
    fresh: string;
    install: string;
    open: string;
    kicker: string;
    loading: string;
    loadFailed: string;
    retry: string;
    steps: string;
    surfaces: string;
    versions: string;
    version: (version: string) => string;
    urgent: string;
    replaceOther: string;
    revokedBody: (reason: string) => string;
    freshBody: string;
    actionsOff: string;
    uninstall: string;
    installing: string;
    installedNote: string;
    close: string;
  };
};

export const zhCN: SettingsPluginMarketText = {
  count: (count) => `共 ${count} 个插件`,
  indexUpdated: (time) => `插件列表 ${time} 更新过`,
  cachedAt: (time) => `现在看到的是 ${time} 的列表`,
  installedLink: (count) => `已装 ${count} 个 ›`,
  refresh: "刷新",
  refreshing: "正在刷新…",
  installFromFile: "从文件安装…",
  search: "搜索插件，比如 天气、GitHub、番茄钟",
  clearSearch: "清除搜索",
  categoriesLabel: "分类",
  allCategories: "全部分类",
  surfacesLabel: "市场类型",
  surfaces: { island: "岛插件", "desktop-widget": "桌面组件", actions: "动作" },
  surfaceHint: {
    island: "扩展岛页面、收起的岛、侧边翼、搜索与服务生态。",
    "desktop-widget": "常驻在桌面壁纸上方的小组件，复用岛内数据并支持自定义样式与背景。",
    actions: "审核上架的轻量步骤动作，支持剪贴板、划词与快捷键触发。",
  },
  scopeLabel: "列表范围",
  scope: { curated: "精选", all: "全部插件" },
  scopeHint: {
    curated: "官方的，以及审核过、上架满 3 天、这台电脑能用的插件。",
    all: "市场里的所有插件，包括刚上架、没审核和这台电脑用不了的。",
  },
  sortLabel: "排序",
  sort: { recommended: "推荐", newest: "最新上架", recent: "最近更新" },
  categories: {
    productivity: "效率",
    utilities: "工具",
    todos: "待办",
    information: "资讯",
    developer: "开发",
    media: "媒体",
    ai: "AI",
    appearance: "外观",
    communication: "沟通",
  },
  sections: {
    updates: (count) => `可更新 (${count})`,
    results: (count) => `找到 ${count} 个`,
    count: (count) => `${count} 个`,
    fresh: "还没装的",
    installed: (count) => `已安装 (${count})`,
    showInstalled: "展开",
    hideInstalled: "收起",
    allInstalled: "市场上的插件你都装了。有新插件上架时会出现在这里。",
    moreInAll: (count) => `还有 ${count} 个刚上架、没审核或这台电脑用不了的插件`,
    showAll: "查看全部",
    emptyCuratedCategory: "这个分类里还没有精选插件。",
    emptyDesktopWidgets: "市场里还没有桌面组件。安装带有桌面组件能力的插件后，可在此一键放到桌面。",
    desktopWidgetsBanner: "桌面组件复用岛内数据与统一权限体系，支持在「外观 → 桌面组件」调节透明度、液态玻璃与背景轮播。",
    openDesktopWidgetsSettings: "管理桌面组件",
    weeklyNew: {
      heading: "近 7 天上新",
      installed: "已装",
      staged: "已备好",
      stagedByKind: {
        ready: "已备好",
        preparing: "准备中",
        invalid: "校验失败",
        rolledBack: "已回滚",
        waiting: "等待中",
      },
      update: "可更新",
      openTitle: (name) => `查看「${name}」详情`,
    },
  },
  updateAll: {
    all: "全部更新",
    some: (count) => `一键更新 ${count} 个`,
    running: (done, total) => `正在更新 ${done}/${total}`,
    skipped: "换了签名密钥的插件不在一键更新里，要点「查看并更新」单独确认。",
    failed: (count) => `${count} 个没更新成功：`,
  },
  trustLine: "市场里的插件都经过签名校验；名字旁带对勾的是浮屿团队发布的官方插件。",
  downloadSource: (name, time) => `最近一次下载走的是 ${name}（${time}）。连不上 GitHub 时会自动换镜像，签名照样校验。`,
  settingsSearch: { heading: "插件市场里有", installed: "已安装", open: (name) => `在插件市场查看「${name}」` },
  loading: "正在读取市场目录…",
  loadingFirst: "第一次打开，正在下载市场目录…连不上 GitHub 时会自动换镜像，可能要等十几秒。",
  offline: {
    title: "插件功能没在运行",
    body: "插件功能开着并且启动好之后，才能逛市场和安装插件。去插件页看看是怎么回事。",
    openPlugins: "去插件页",
  },
  error: {
    cachedTitle: "没连上插件市场",
    cachedBody: (time) => (time ? `下面是 ${time} 的缓存，能装的照样能装，最新的版本可能没列出来。` : "下面是上次读到的目录，能装的照样能装，最新的版本可能没列出来。"),
    retry: "重试",
    title: "连不上插件市场",
    body: "检查一下网络或代理再试。已经装好的插件不受影响。",
  },
  emptyIndex: {
    title: "还没有读到市场目录",
    body: "点「刷新」从插件市场取一次目录；有 .fuyu 文件也可以直接从文件安装。",
  },
  noResult: {
    title: (query) => `没找到「${query}」`,
    body: "换个说法试试，拼音、英文名、作者名都能搜；也可以按分类看看。",
    fromFile: "有 .fuyu 文件？从文件安装",
    buildOwn: "自己做一个插件",
  },
  card: {
    originTag: (name) => `团队源 · ${name}`,
    sourceMismatch: (name) => `装自「${name}」，不在这里更新`,
    officialSource: "官方市场",
    officialTitle: "浮屿团队发布",
    officialPublisher: "浮屿团队",
    isNew: "新上架",
    isNewTitle: "首次上架不到 14 天",
    recentUpdate: (version) => `刚更新 v${version}`,
    recentUpdateTitle: "7 天内发布了新版本",
    fresh: "刚上架",
    freshTag: "上架不到 3 天",
    freshTagTitle: "刚上架的插件用的人还少。浮屿等 3 天没发现问题，才把它放进「精选」；想现在装也可以。",
    noDescription: "暂无简介",
    revoked: "已撤销",
    network: "联网",
    noNetwork: "不联网",
    install: "安装",
    update: (version) => `更新到 v${version}`,
    installed: "已安装",
    stagedBadge: "已备好",
    stagedBadges: {
      ready: "已备好",
      preparing: "准备中",
      invalid: "校验失败",
      rolledBack: "已回滚",
      waiting: "等待中",
    },
    stagedMigration: (builtinName, kind = "ready") => {
      if (kind === "preparing") return `正在准备，暂由内置${builtinName}运行`;
      if (kind === "invalid") return `校验失败，暂由内置${builtinName}运行`;
      if (kind === "rolledBack") return `已回滚，暂由内置${builtinName}运行`;
      if (kind === "waiting") return `等待中，暂由内置${builtinName}运行`;
      return `已准备好，暂由内置${builtinName}运行`;
    },
    manage: "管理",
    manageBuiltinTitle: (builtinName) => `前往内置「${builtinName}」设置`,
    openOnIsland: "在岛上打开",
    openOnIslandTitle: (name) => `展开岛，切到「${name}」`,
    desktopWidgetTag: "桌面组件",
    hybridWidgetTag: "岛+桌面",
    addToDesktop: "放到桌面",
    addedToDesktop: "已在桌面",
    addToDesktopTitle: (name) => `把「${name}」添加到桌面组件画布`,
    curationTier: { recommended: "维护者推荐", verified: "已审核" },
    installs: (formatted) => `${formatted} 次安装`,
    shotCount: (count) => `共 ${count} 张`,
    needsFuyu: (range) => `需要浮屿 ${range}`,
    needsNewerFuyu: "需要更新浮屿",
    goUpdate: "去更新",
    platform: "不支持当前系统",
    unavailable: "暂时不能安装",
    review: "查看并更新",
    updateLine: (from, to) => `v${from} → v${to}`,
    urgent: "紧急修复",
  },
  detail: {
    teamSourceTag: (name) => `团队源 · ${name}`,
    loading: "正在读取插件详情…",
    tabsLabel: "插件详情",
    tabs: { readme: "说明", changelog: "更新日志", versions: "版本" },
    beta: { label: "订阅测试版", hint: "订阅后，这个插件会装和更新到作者发的测试版（版本号带 -beta 这类后缀）。测试版可能不稳定，随时关掉就回到正式版；其他插件不受影响。", available: (version) => `有测试版 v${version}`, subscribedNone: "已订阅，目前没有比正式版更新的测试版", failed: "没能切换，稍后再试", tag: "测试版" },
    noReadme: "作者没有写说明。",
    noChangelog: "作者没有写更新日志。",
    noVersions: "没有版本记录。",
    reviewed: "已审核",
    urgent: "紧急修复",
    current: "已装",
    info: { version: "版本", size: "大小", updated: "更新于", requires: "需要", enhances: "可增强", platforms: "平台", license: "协议", installs: "安装量" },
    requiresFuyu: (range) => `浮屿 ${range}`,
    official: "浮屿团队",
    community: "社区插件",
    curated: "精选",
    stagedMigrationBody: (builtinName, kind = "ready") => {
      if (kind === "preparing") return `正在准备，暂由内置${builtinName}运行。准备完成前，它的开关和选项仍在内置${builtinName}设置里。`;
      if (kind === "invalid") return `校验失败，暂由内置${builtinName}运行。重新校验或重装前，它的开关和选项仍在内置${builtinName}设置里。`;
      if (kind === "rolledBack") return `已回滚，暂由内置${builtinName}运行。问题修复前，它的开关和选项仍在内置${builtinName}设置里。`;
      if (kind === "waiting") return `等待中，暂由内置${builtinName}运行。切换完成前，它的开关和选项仍在内置${builtinName}设置里。`;
      return `已准备好，暂由内置${builtinName}运行。切换完成前，它的开关和选项仍在内置${builtinName}设置里。`;
    },
    reviewHeading: { recommended: "维护者推荐", verified: "维护者已审核" },
    reviewedByLine: (reviewer, date) => (date ? `由 @${reviewer} 审核于 ${date}` : `由 @${reviewer} 审核`),
    likes: (count) => `👍 ${count}`,
    links: { repository: "源码仓库", homepage: "主页", bugs: "反馈问题", funding: "赞助" },
    commands: "命令与快捷键",
    screenshots: "截图",
    zoomShot: (index, total) => `放大看第 ${index} 张截图，共 ${total} 张`,
    viewer: { label: "截图", prev: "上一张", next: "下一张", close: "关闭", position: (index, total) => `${index} / ${total}` },
    platforms: { win32: "Windows", darwin: "macOS", linux: "Linux" },
    close: "关闭",
    try: {
      open: "试用",
      openTitle: "不安装，在单独的试用窗口里用示例数据点开它的岛上页面",
      title: "试用 · 示例数据",
      loading: "正在下载试用包…",
      opened: "已在单独的试用窗口里打开。试用页卡住时只卡那个窗口，关掉它就行。",
      none: "这个版本没有试用包。",
      close: "关闭试用",
      note: "这是插件的岛上页面在示例数据上运行，和装上后的样子可能有出入。试用页不联网，碰不到你的数据和浮屿的设置；点了示例没接住的操作会提示一句。",
      theme: { dark: "深色", light: "浅色" },
      frameTitle: (name) => `试用 ${name}`,
    },
  },
  capabilities: {
    heading: "它会做什么",
    titles: {
      replaces: "替换浮屿自带的功能",
      reads: "能看到",
      controls: "能替你操作",
      network: "连接这些地址",
      runPrograms: "运行电脑上的程序",
      files: "读写电脑上的文件",
      nodeSensitive: "用到系统底层能力",
      nodeApis: "用到其他基础功能",
    },
    abilities: {
      app: "你在用哪个应用（只有程序名）、是否空闲和锁屏",
      pointerGlobal: "鼠标在屏幕上的位置",
      pointerRegion: "鼠标进出它设的区域",
      windows: "别的应用打开的窗口：标题、位置和所在显示器",
      clipboard: "剪贴板记录",
      transcripts: "AI 代理的对话记录",
      agents: "AI 代理的会话和用量",
      approvals: "等你批准的 AI 代理操作",
      systemState: "音量、亮度、电量和占内存多的应用",
      calendar: "你的日程",
      todos: "你的待办和每日笔记",
      media: "正在播放的音乐和视频",
      fileShelf: "文件中转里的文件",
      decideApprovals: "替你批准或拒绝 AI 代理的操作",
      accounts: "用你登录过的网站账号发请求",
      promptAgents: "给 AI 代理发消息",
      paste: "往当前窗口粘贴文字",
      apps: "打开应用、清理占内存的应用",
      keepAwake: "让电脑保持唤醒，锁屏、睡眠或关掉屏幕",
      volume: "调音量、换声音输出设备",
      brightness: "调屏幕亮度",
      editTodos: "增改你的待办和笔记",
      playback: "播放、暂停和切歌",
      submitApprovals: "发来要你批准的请求",
      arrangeWindows: "移动、改大小、最小化和分屏别的应用的窗口",
      radios: "开关蓝牙和 Wi-Fi",
      typing: "往最前面的应用里打字和按键",
      screenCapture: "看窗口位置、截取屏幕画面",
      ocr: "识别图片里的文字和二维码",
      dragFiles: "把文件拖到其他应用",
      biometrics: "调系统 Touch ID 验证本人",
      mcpServers: "调用你允许的 MCP 服务器",
      agentTools: "给 AI 代理提供工具（第三方插件的默认关）",
      islandSurfaceElevated: "在岛上使用高优先显示、下垂提示或紧急预览卡（需手动开启）",
      islandSurfaceForceReveal: "在岛贴边时请求强制探出（需手动开启）",
      islandSurfaceUrgentPage: "在紧急事件时自动弹起自己的岛页面（需手动开启）",
      islandSurfaceStatus: "参与全岛单一状态灯显示（需手动开启）",
    },
    moduleHint: (list) => `用到的 Node 模块：${list}`,
    note: "这是插件自己说明的，浮屿不保证它只做这些。",
  },
  confirm: {
    teamSourceLine: (name) => `来自「${name}」团队源，非浮屿官方审核`,
    teamSourceTitle: (name) => `来自「${name}」团队源`,
    teamSourceBody: "这个插件由团队自己签名发布，没有经过浮屿官方审核。只在你认识并信任这个团队时安装；它能做什么列在下面。",
    switchedFrom: (name) => `现在装着的是「${name}」来源的版本`,
    install: (name) => `安装「${name}」？`,
    update: (name, version) => `更新「${name}」到 v${version}？`,
    file: (name) => `从文件安装「${name}」？`,
    official: "浮屿团队 · 官方",
    localFile: "本地文件",
    firstTitle: (publisher) => `第一次安装 ${publisher} 发布的插件`,
    firstBody: "市场核对过这个插件的签名。安装后会记下发布者的签名，以后它换签名密钥时浮屿会再问你。",
    freshInstall: "这个版本上架不到 3 天。浮屿平时等 3 天再自动推送新版本，你现在装就是立刻装。",
    freshUpdate: "这个版本上架不到 3 天，平时会等 3 天再自动更新；现在更新就是立刻换上。",
    revocationsUnchecked: "撤销名单现在没更新成，没法确认这个版本有没有被撤回。",
    revocationsUncheckedMany: "撤销名单现在没更新成，没法确认这些版本有没有被撤回。",
    keyTitle: "作者换了签名密钥",
    keyBody: "新版本用的签名和你装的版本不一样。如果不确定是不是作者本人，可以先不更新，旧版本照常运行。",
    signerChangedTitle: "签名与已装版本不同",
    signerChangedBody: "这个文件会替换已安装的同名插件，但签名人和已装版本不一样。安装后按新插件对待：原有的信任、授权和保存的密钥都会清除。",
    fileTitle: "这个插件未签名，也没经过市场审核",
    fileBody: (fileName) => `它来自本地文件 ${fileName}，包内没有签名。只在你信任作者时安装，安装后会标为「未验证」。`,
    fileBodyUnknown: "它来自本地文件，包内没有签名。只在你信任作者时安装，安装后会标为「未验证」。",
    fileMismatchTitle: "签名校验未通过",
    fileMismatchBody: (fileName) => `${fileName} 的签名不匹配、内容可能被改过，或签名密钥不在本机可信列表里。如确认信任作者仍可安装，安装后会标为「未验证」。`,
    fileMismatchBodyUnknown: "包内签名不匹配、内容可能被改过，或签名密钥不在本机可信列表里。如确认信任作者仍可安装，安装后会标为「未验证」。",
    fileVerifiedMarketTitle: "已通过浮屿签名校验",
    fileVerifiedMarketBody: (keyId) => `文件签名与浮屿钉扎公钥匹配（密钥 ${keyId}），包内容未被篡改。`,
    fileVerifiedAuthorTitle: "已通过作者签名校验",
    fileVerifiedAuthorBody: (keyId) => `文件签名与已知作者公钥匹配（密钥 ${keyId}），包内容未被篡改。`,
    fileOfficialBlockedTitle: "官方插件签名校验未通过，已拒绝安装",
    fileOfficialBlockedNoIndex: "这台电脑还没联网验证过官方插件签名，联网一次并刷新插件市场后即可安装。",
    fileOfficialBlockedRevocationsMissing: "这台电脑缺少已验证的撤销名单缓存，无法离线确认该官方插件未被撤销。请联网并刷新插件市场后再安装。",
    fileOfficialBlockedRevocationsStale: "这台电脑缓存的撤销名单已过期或落后于市场目录，无法离线确认该官方插件未被撤销。请联网并刷新插件市场后再安装。",
    fileOfficialBlockedMissing: "这个包声明为浮屿官方插件（@fuyu/*），但缺少官方签名。为防止冒充与篡改，官方包必须通过浮屿钉扎公钥校验，无法继续安装。",
    fileOfficialBlockedMismatch: "这个包声明为浮屿官方插件（@fuyu/*），但签名与浮屿钉扎公钥不匹配（可能被篡改或伪造），已拒绝安装。",
    fileRevokedTitle: "该版本已被市场撤销，无法安装",
    fileRevokedBody: "市场已撤销并停用这个版本，无法从本地文件安装。请等待作者发布新版或市场撤回撤销。",
    fileRevokedBodyWithReason: (reason) => `市场已撤销并停用这个版本（${reason}），无法从本地文件安装。`,
    manualOff: "安装时会打开「允许从文件安装插件」；在插件页右上角的 ⋯ 菜单里可以再关掉。",
    manualOn: "「允许从文件安装插件」已经打开；在插件页右上角的 ⋯ 菜单里可以关掉。",
    facts: { version: "版本", sha256: "SHA-256", size: "大小", published: "发布于" },
    versionChange: (from, to) => `v${from} → v${to}`,
    notes: { title: "这次更新了什么", loading: "正在读取更新说明…", none: "作者没有写这一版的更新说明。" },
    progress: {
      label: "安装进度",
      download: (received, total) => (total ? `正在下载 ${received} / ${total}` : `正在下载 ${received}`),
      dependency: (name, step, steps) => `先装它需要的「${name}」（${step}/${steps}）`,
      install: "正在校验并安装…",
      start: "装好了，正在启动…",
    },
    requiredPluginsTitle: "将一并安装必需依赖",
    requiredPluginsBody: "此插件依赖以下尚未安装的插件，确认后会一起下载安装：",
    fileRequiredPluginsTitle: "缺少必需依赖插件",
    fileRequiredPluginsBody: "此插件依赖以下尚未安装的插件；装好后需再安装它们才能运行：",
    securityNote: "装上后它能读写文件、联网、运行程序，浮屿不会逐项拦；控制电脑、读取选中的文字这类浮屿提供的能力，要你允许才能用。只装你信任的插件。",
    cancel: "取消",
    notNow: "暂不更新",
    confirmInstall: "安装",
    confirmTrust: "信任并安装",
    confirmUpdate: "更新",
    confirmKey: "确认是作者本人，更新",
    confirmFile: "仍然安装",
    installing: "正在安装…",
    restricted: {
      title: "装好后先受限运行",
      body: "它没有经过浮屿审核，信任后才加载界面，在那之前岛上、桌面和设置里都看不到它。它只能读写自己的文件夹，不能运行程序，也不能用你保存的密钥；仍然可以联网。",
      disabledHeading: "受限时，它想用的这些用不了：",
      kinds: {
        replaces: "替换浮屿自带的功能",
        provides: "给其他插件提供功能",
        permissions: "控制电脑、截屏等操作",
        windows: "独立窗口和托盘卡片",
        binaries: "运行附带的程序",
        secrets: "使用保存的密钥和账号",
        hostApis: "控制岛、设置等",
        nodeApis: "运行程序、读写其他文件",
      },
      trustToggle: "信任它，不受限制地运行",
      trustHint: "装好后浮屿会再弹窗问你一次。信任后会加载它的界面，它能读写你的文件、运行程序、用你保存的密钥。只在来源可靠时勾选。",
      confirmTrustInstall: "信任并安装",
    },
  },
  sources: {
    title: "团队源",
    intro: "团队源让你安装团队自己签名发布的插件。只加你认识并信任的团队：它的插件没有经过浮屿官方审核，装之前仍会逐个确认权限；官方插件的名字不会被团队源占用。",
    official: "浮屿官方市场",
    status: { ok: "正常", error: "出错，已暂停", pending: "等待首次刷新" },
    count: (count) => `${count} 个插件`,
    updated: (time) => `更新于 ${time}`,
    refresh: "刷新",
    refreshing: "正在刷新…",
    remove: "移除",
    removing: "正在移除…",
    removeTitle: (name) => `移除团队源「${name}」？`,
    removeBody: "它的索引缓存会删掉。已经装好的插件不会被卸载，也不会被别的来源替换。",
    removeKeep: (count) => `从它装的 ${count} 个插件会保留，但不再更新，要换来源得先卸载。`,
    removeConfirm: "移除团队源",
    cancel: "取消",
    close: "关闭",
    add: "添加团队源…",
    ignoredOfficial: (names) => `这些名字属于官方市场，已忽略：${names}`,
    ignoredConflict: (name, others) => `${name} 也由「${others}」提供，同名插件不会自动选来源，已暂停显示`,
    form: {
      title: "添加团队源",
      name: "名称",
      namePlaceholder: "比如 公司名或团队名",
      indexUrl: "索引地址（https）",
      indexKey: "索引公钥",
      indexKeyHint: "向团队管理员要，不要从陌生人发来的链接里取。",
      revokedUrl: "撤销名单地址（https）",
      revocationKey: "撤销名单公钥",
      optional: "可选，两项一起填",
      next: "下一步：核对公钥",
      back: "返回修改",
    },
    confirm: {
      title: "核对这把公钥",
      fingerprint: "公钥指纹",
      warning: "加上之后，拿这把公钥签名的索引就能给你推荐插件。请向团队管理员当面或经另一个渠道核对这个指纹一致，再添加。",
      check: "我已和团队核对过，指纹一致",
      add: "添加团队源",
      adding: "正在添加…",
    },
    errors: {
      "source-insecure": "地址必须以 https:// 开头",
      "source-untrusted": "这把公钥已经属于官方市场或另一个团队源，不能再用",
      "source-duplicate": "这个团队源已经添加过了",
      "source-unconfirmed": "还没确认公钥指纹",
      "bad-signature": "索引的签名和你填的公钥对不上，没有添加",
      "bad-trust": "索引公钥和撤销名单公钥不能是同一把",
      invalid: "索引内容不合格（比如带了官方标记），没有添加",
      network: "连不上这个地址",
      "bad-params": "名称、地址或公钥格式不对，或名称冒充官方",
    },
    reasons: { "bad-signature": "签名对不上", invalid: "内容不合格", expired: "索引已过期", "bad-trust": "公钥冲突", network: "连不上", "older-serial": "收到了更旧的版本" },
  },
  bundles: {
    heading: "套装",
    hint: "搭配着用的几个插件，一次装好",
    count: (count) => `${count} 个插件`,
    owned: (owned, total) => `已装 ${owned} / ${total}`,
    installAll: "全部安装",
    installRest: (count) => `安装其余 ${count} 个`,
    installUsable: (count) => `安装可用的 ${count} 个`,
    done: "已全部安装",
    doneUsable: "能装的都装了",
    title: (name) => `安装套装「${name}」？`,
    titleMany: (count) => `安装这 ${count} 个套装？`,
    willInstall: "将安装",
    disabled: "已安装，已停用",
    warned: "市场有提示，请单独安装",
    failed: "没装上",
    outside: (publishers) => `其中有不是浮屿团队发布的插件，发布者：${publishers}。市场核对过它们的签名。`,
    fresh: "其中有上架不到 3 天的版本。浮屿平时等 3 天再自动推送新版本，你现在装就是立刻装。",
    note: "装完后每个插件各自更新、停用和卸载，不会留下「套装」。",
    confirm: (count) => `安装 ${count} 个插件`,
    installedResult: (count) => `装好了 ${count} 个，在插件页能看到。`,
    retry: "重试没装上的",
    close: "完成",
  },
  actions: {
    chip: "动作",
    hint: "动作是几步固定的操作：拿选中的文字去搜、存成待办、问 AI。装之前每一步都能看到，市场审过才上架。",
    count: (count) => `共 ${count} 个动作`,
    empty: "市场里还没有动作",
    noMatch: "没有找到相关的动作",
    official: "官方",
    by: (github) => `@${github} 发布`,
    installed: "已安装",
    other: "已有同名动作",
    off: "已关闭",
    revoked: "已被市场撤销",
    blocked: "要先更新浮屿",
    update: (version) => `可更新到 ${version}`,
    fresh: "刚发布",
    install: "安装",
    open: "详情",
    kicker: "市场里的动作",
    loading: "正在读取动作文件…",
    loadFailed: "动作文件没读到",
    retry: "重试",
    steps: "步骤（只读）",
    surfaces: "出现在",
    versions: "版本",
    version: (version) => `版本 ${version}`,
    urgent: "安全更新",
    replaceOther: "你已经有一个同名动作（来自文件或链接），安装后换成市场审过的这一版。",
    revokedBody: (reason) => `市场撤销了这个版本：${reason}。它已经停用，等作者发新版或市场撤回撤销。`,
    freshBody: "这个版本发布还不到 3 天，自动更新会再等等；现在装就是跳过等待。",
    actionsOff: "「动作」功能关着，打开后才能安装。",
    uninstall: "卸载",
    installing: "正在安装…",
    installedNote: "装好了，在「动作」页里能改快捷键、关掉或卸载。市场发新版会自动更新。",
    close: "关闭",
  },
};

export const en: SettingsPluginMarketText = {
  count: (count) => `${count} plugin${count === 1 ? "" : "s"}`,
  indexUpdated: (time) => `Plugin list updated ${time}`,
  cachedAt: (time) => `Showing the list from ${time}`,
  installedLink: (count) => `${count} installed ›`,
  refresh: "Refresh",
  refreshing: "Refreshing…",
  installFromFile: "Install from file…",
  search: "Search plugins, e.g. weather, GitHub, pomodoro",
  clearSearch: "Clear search",
  categoriesLabel: "Categories",
  allCategories: "All categories",
  surfacesLabel: "Market type",
  surfaces: { island: "Island plugins", "desktop-widget": "Desktop widgets", actions: "Actions" },
  surfaceHint: {
    island: "Extend island pages, collapsed bar, side docks, search, and services.",
    "desktop-widget": "Pin customizable widgets above your desktop wallpaper using island data.",
    actions: "Reviewed multi-step actions for clipboard, text selection, and shortcuts.",
  },
  scopeLabel: "Catalog scope",
  scope: { curated: "Curated", all: "All plugins" },
  scopeHint: {
    curated: "Official plugins, plus reviewed ones listed for at least 3 days that run on this computer.",
    all: "Every plugin in the market, including newly listed, unreviewed and incompatible ones.",
  },
  sortLabel: "Sort",
  sort: { recommended: "Recommended", newest: "Newest", recent: "Recently updated" },
  categories: {
    productivity: "Productivity",
    utilities: "Utilities",
    todos: "To-dos",
    information: "News & info",
    developer: "Developer",
    media: "Media",
    ai: "AI",
    appearance: "Look",
    communication: "Communication",
  },
  sections: {
    updates: (count) => `Updates (${count})`,
    results: (count) => `${count} result${count === 1 ? "" : "s"}`,
    count: (count) => `${count}`,
    fresh: "Not installed",
    installed: (count) => `Installed (${count})`,
    showInstalled: "Show",
    hideInstalled: "Hide",
    allInstalled: "You have every plugin in the market. New ones will show up here.",
    moreInAll: (count) => `${count} more newly listed, unreviewed or incompatible plugin${count === 1 ? "" : "s"}`,
    showAll: "Show all",
    emptyCuratedCategory: "No curated plugins in this category yet.",
    emptyDesktopWidgets: "No desktop widgets in the market yet. Install plugins that provide desktop widgets to pin them to your desktop.",
    desktopWidgetsBanner: "Desktop widgets reuse island data and permissions, with per-card opacity, liquid glass, and background rotation in Appearance › Desktop widgets.",
    openDesktopWidgetsSettings: "Manage desktop widgets",
    weeklyNew: {
      heading: "New in the last 7 days",
      installed: "Installed",
      staged: "Prepared",
      stagedByKind: {
        ready: "Prepared",
        preparing: "Preparing",
        invalid: "Check failed",
        rolledBack: "Rolled back",
        waiting: "Waiting",
      },
      update: "Update",
      openTitle: (name) => `View details for “${name}”`,
    },
  },
  updateAll: {
    all: "Update all",
    some: (count) => (count === 1 ? "Update 1 plugin" : `Update ${count} plugins`),
    running: (done, total) => `Updating ${done}/${total}`,
    skipped: "Plugins signed with a new key are left out; use Review & update on each to confirm it.",
    failed: (count) => `${count} didn't update:`,
  },
  trustLine: "Every plugin in the market is signature-checked; a check mark next to the name means it's an official plugin from the Fuyu team.",
  downloadSource: (name, time) => `Last downloaded through ${name} (${time}). When GitHub can't be reached it switches to a mirror; signatures are still checked.`,
  settingsSearch: { heading: "In the plugin market", installed: "Installed", open: (name) => `See ${name} in the plugin market` },
  loading: "Loading the market…",
  loadingFirst: "First visit: downloading the market list… If GitHub can't be reached, Fuyu switches to a mirror, which can take a little longer.",
  offline: {
    title: "Plugins aren't running",
    body: "Plugins need to be on and started before you can browse the market or install anything. Check the plugin page to see why.",
    openPlugins: "Open plugin page",
  },
  error: {
    cachedTitle: "Couldn't reach the plugin market",
    cachedBody: (time) => (time ? `Showing the cache from ${time}. You can still install from it, but the newest versions may be missing.` : "Showing the last catalog Fuyu read. You can still install from it, but the newest versions may be missing."),
    retry: "Retry",
    title: "Can't reach the plugin market",
    body: "Check your network or proxy and try again. Installed plugins keep working.",
  },
  emptyIndex: {
    title: "No market catalog yet",
    body: "Click Refresh to fetch the catalog once. Got a .fuyu file? You can install it directly.",
  },
  noResult: {
    title: (query) => `Nothing found for “${query}”`,
    body: "Try other words, the English name or the author, or browse by category.",
    fromFile: "Got a .fuyu file? Install it",
    buildOwn: "Build your own plugin",
  },
  card: {
    originTag: (name) => `Team source · ${name}`,
    sourceMismatch: (name) => `Installed from "${name}", not updated here`,
    officialSource: "Official market",
    officialTitle: "Published by the Fuyu team",
    officialPublisher: "Fuyu team",
    isNew: "New",
    isNewTitle: "First listed in the last 14 days",
    recentUpdate: (version) => `Updated v${version}`,
    recentUpdateTitle: "New version released in the last 7 days",
    fresh: "Just listed",
    freshTag: "Listed under 3 days",
    freshTagTitle: "Few people have used it yet. Fuyu waits 3 days without problems before adding it to Curated; you can still install it now.",
    noDescription: "No description yet",
    revoked: "Revoked",
    network: "Network",
    noNetwork: "Offline",
    install: "Install",
    update: (version) => `Update to v${version}`,
    installed: "Installed",
    stagedBadge: "Prepared",
    stagedBadges: {
      ready: "Prepared",
      preparing: "Preparing",
      invalid: "Check failed",
      rolledBack: "Rolled back",
      waiting: "Waiting",
    },
    stagedMigration: (builtinName, kind = "ready") => {
      if (kind === "preparing") return `Preparing; run by built-in ${builtinName} for now`;
      if (kind === "invalid") return `Verification failed; run by built-in ${builtinName} for now`;
      if (kind === "rolledBack") return `Rolled back; run by built-in ${builtinName} for now`;
      if (kind === "waiting") return `Waiting; run by built-in ${builtinName} for now`;
      return `Ready; run by built-in ${builtinName} for now`;
    },
    manage: "Manage",
    manageBuiltinTitle: (builtinName) => `Open built-in ${builtinName} settings`,
    openOnIsland: "Open on island",
    openOnIslandTitle: (name) => `Expand the island and switch to “${name}”`,
    desktopWidgetTag: "Desktop widget",
    hybridWidgetTag: "Island + Desktop",
    addToDesktop: "Pin to desktop",
    addedToDesktop: "On desktop",
    addToDesktopTitle: (name) => `Pin “${name}” to your desktop widget canvas`,
    curationTier: { recommended: "Recommended", verified: "Verified" },
    installs: (formatted) => `${formatted} installs`,
    shotCount: (count) => `${count} screenshots`,
    needsFuyu: (range) => `Needs Fuyu ${range}`,
    needsNewerFuyu: "Needs a newer Fuyu",
    goUpdate: "Update",
    platform: "Not for this system",
    unavailable: "Can't install now",
    review: "Review & update",
    updateLine: (from, to) => `v${from} → v${to}`,
    urgent: "Urgent fix",
  },
  detail: {
    teamSourceTag: (name) => `Team source · ${name}`,
    loading: "Loading plugin details…",
    tabsLabel: "Plugin details",
    tabs: { readme: "Overview", changelog: "Changelog", versions: "Versions" },
    beta: { label: "Get beta versions", hint: "While on, this plugin installs and updates to the author's beta builds (versions with a suffix like -beta). Betas can be unstable; turn it off to go back to stable releases. Other plugins are not affected.", available: (version) => `Beta v${version} available`, subscribedNone: "Subscribed; no beta is newer than the stable release yet", failed: "Could not switch, try again later", tag: "Beta" },
    noReadme: "The author didn't write a description.",
    noChangelog: "The author didn't write a changelog.",
    noVersions: "No version history.",
    reviewed: "Reviewed",
    urgent: "Urgent fix",
    current: "Installed",
    info: { version: "Version", size: "Size", updated: "Updated", requires: "Requires", enhances: "Enhances", platforms: "Platforms", license: "License", installs: "Installs" },
    requiresFuyu: (range) => `Fuyu ${range}`,
    official: "Fuyu team",
    community: "Community",
    curated: "Curated",
    stagedMigrationBody: (builtinName, kind = "ready") => {
      if (kind === "preparing") return `Preparing; run by built-in ${builtinName} for now. Until preparation finishes, manage its options in the built-in ${builtinName} settings.`;
      if (kind === "invalid") return `Verification failed; run by built-in ${builtinName} for now. Until it is verified or reinstalled, manage its options in the built-in ${builtinName} settings.`;
      if (kind === "rolledBack") return `Rolled back; run by built-in ${builtinName} for now. Until an update fixes the issue, manage its options in the built-in ${builtinName} settings.`;
      if (kind === "waiting") return `Waiting; run by built-in ${builtinName} for now. Until the switchover finishes, manage its options in the built-in ${builtinName} settings.`;
      return `Ready; run by built-in ${builtinName} for now. Until the switchover finishes, manage its options in the built-in ${builtinName} settings.`;
    },
    reviewHeading: { recommended: "Maintainer recommended", verified: "Maintainer verified" },
    reviewedByLine: (reviewer, date) => (date ? `Reviewed by @${reviewer} on ${date}` : `Reviewed by @${reviewer}`),
    likes: (count) => `👍 ${count}`,
    links: { repository: "Source", homepage: "Homepage", bugs: "Report an issue", funding: "Sponsor" },
    commands: "Commands & shortcuts",
    screenshots: "Screenshots",
    zoomShot: (index, total) => `View screenshot ${index} of ${total}`,
    viewer: { label: "Screenshot", prev: "Previous", next: "Next", close: "Close", position: (index, total) => `${index} / ${total}` },
    platforms: { win32: "Windows", darwin: "macOS", linux: "Linux" },
    close: "Close",
    try: {
      open: "Try",
      openTitle: "Open its island page on sample data in a separate try window, without installing it",
      title: "Try · sample data",
      loading: "Downloading the try package…",
      opened: "Opened in a separate try window. If the try page hangs, only that window does; just close it.",
      none: "This version has no try package.",
      close: "Close the try",
      note: "This is the plugin's island page running on sample data; once installed it may look a little different. The try page has no network access and cannot reach your data or Fuyu's settings; a click the sample does not answer shows a note.",
      theme: { dark: "Dark", light: "Light" },
      frameTitle: (name) => `Try ${name}`,
    },
  },
  capabilities: {
    heading: "What it does",
    titles: {
      replaces: "Replaces features that come with Fuyu",
      reads: "Can see",
      controls: "Can act for you",
      network: "Connects to these addresses",
      runPrograms: "Runs programs on this computer",
      files: "Reads and writes files on this computer",
      nodeSensitive: "Uses low-level system features",
      nodeApis: "Uses other basic features",
    },
    abilities: {
      app: "which app you're using (program name only), and whether you're idle or locked",
      pointerGlobal: "where the pointer is on screen",
      pointerRegion: "when the pointer enters or leaves its areas",
      windows: "other apps' open windows: titles, positions and displays",
      clipboard: "your clipboard history",
      transcripts: "AI agent conversations",
      agents: "AI agent sessions and usage",
      approvals: "AI agent actions waiting for your approval",
      systemState: "volume, brightness, battery and the apps using the most memory",
      calendar: "your calendar events",
      todos: "your to-dos and daily notes",
      media: "the music or video that's playing",
      fileShelf: "files on the file shelf",
      decideApprovals: "approve or deny AI agent actions for you",
      accounts: "make requests as you on sites you've signed in to",
      promptAgents: "send messages to AI agents",
      paste: "paste text into the current window",
      apps: "open apps and free up memory from apps",
      keepAwake: "keep the computer awake, lock the screen, sleep or turn the screens off",
      volume: "change the volume and sound output",
      brightness: "change screen brightness",
      editTodos: "add and change your to-dos and notes",
      playback: "play, pause and skip tracks",
      submitApprovals: "send you requests to approve",
      arrangeWindows: "move, resize, minimize and snap other apps' windows",
      radios: "turn Bluetooth and Wi-Fi on or off",
      typing: "type and press keys in the app in front",
      screenCapture: "see where windows are and capture the screen",
      ocr: "recognize text and QR codes from images",
      dragFiles: "drag files to other apps",
      biometrics: "confirm it is you with Touch ID",
      mcpServers: "call the MCP servers you allow",
      agentTools: "offer tools to AI agents (off by default for third-party plugins)",
      islandSurfaceElevated: "use high-priority island placement, drop-down rows, or urgent preview cards (off by default)",
      islandSurfaceForceReveal: "request forced peek-out when the island is tucked (off by default)",
      islandSurfaceUrgentPage: "pop up its own island page for urgent events (off by default)",
      islandSurfaceStatus: "drive the island's single status light (off by default)",
    },
    moduleHint: (list) => `Node modules it uses: ${list}`,
    note: "This is what the plugin says about itself; Fuyu can't guarantee it does nothing else.",
  },
  confirm: {
    teamSourceLine: (name) => `From the "${name}" team source, not reviewed by Fuyu`,
    teamSourceTitle: (name) => `From the "${name}" team source`,
    teamSourceBody: "This plugin is signed and published by the team itself and was not reviewed by Fuyu. Install it only if you know and trust that team; what it can do is listed below.",
    switchedFrom: (name) => `The installed copy comes from "${name}"`,
    install: (name) => `Install “${name}”?`,
    update: (name, version) => `Update “${name}” to v${version}?`,
    file: (name) => `Install “${name}” from a file?`,
    official: "Fuyu team · Official",
    localFile: "Local file",
    firstTitle: (publisher) => `First plugin from ${publisher}`,
    firstBody: "The market verified this plugin's signature. Fuyu remembers the publisher's key and asks you again if it ever changes.",
    freshInstall: "This version was listed less than 3 days ago. Fuyu normally waits 3 days before pushing new versions; installing now skips that wait.",
    freshUpdate: "This version was listed less than 3 days ago and would normally update in 3 days; updating now switches right away.",
    revocationsUnchecked: "The revocation list could not be updated, so Fuyu can't tell whether this version has been withdrawn.",
    revocationsUncheckedMany: "The revocation list could not be updated, so Fuyu can't tell whether any of these versions has been withdrawn.",
    keyTitle: "The author changed their signing key",
    keyBody: "The new version is signed with a different key than the one you have. If you're not sure it's really the author, skip this update; the current version keeps running.",
    signerChangedTitle: "Signed differently from the installed version",
    signerChangedBody: "This file replaces the installed plugin with the same name, but it isn't signed by the same signer. It's treated as a new plugin: its earlier trust, permissions and saved secrets are cleared.",
    fileTitle: "This plugin isn't signed or reviewed",
    fileBody: (fileName) => `It comes from the local file ${fileName} with no signature. Only install it if you trust the author; it will be marked Unverified.`,
    fileBodyUnknown: "It comes from a local file with no signature. Only install it if you trust the author; it will be marked Unverified.",
    fileMismatchTitle: "Signature check failed",
    fileMismatchBody: (fileName) => `The signature in ${fileName} does not match, the package may have been altered, or the signing key is not in your trusted list. If you still install it, it will be marked Unverified.`,
    fileMismatchBodyUnknown: "The signature does not match, the package may have been altered, or the signing key is not in your trusted list. If you still install it, it will be marked Unverified.",
    fileVerifiedMarketTitle: "Verified by Fuyu's signing key",
    fileVerifiedMarketBody: (keyId) => `The package signature matches Fuyu's pinned key (${keyId}) and its contents are intact.`,
    fileVerifiedAuthorTitle: "Verified by the author's signing key",
    fileVerifiedAuthorBody: (keyId) => `The package signature matches a known author key (${keyId}) and its contents are intact.`,
    fileOfficialBlockedTitle: "Official plugin signature check failed",
    fileOfficialBlockedNoIndex: "This computer hasn't verified official plugin signatures online yet. Connect and refresh the plugin market once to install it.",
    fileOfficialBlockedRevocationsMissing: "No verified revocation list is cached on this computer, so Fuyu cannot confirm this official plugin is not revoked. Connect and refresh the plugin market once to install it.",
    fileOfficialBlockedRevocationsStale: "The cached revocation list on this computer is expired or behind the market catalog, so Fuyu cannot confirm this official plugin is not revoked. Connect and refresh the plugin market once to install it.",
    fileOfficialBlockedMissing: "This package claims to be an official Fuyu plugin (@fuyu/*), but its official signature is missing. Official packages require Fuyu's pinned signature and cannot be installed.",
    fileOfficialBlockedMismatch: "This package claims to be an official Fuyu plugin (@fuyu/*), but its signature does not match Fuyu's pinned key (it may be tampered with or forged) and cannot be installed.",
    fileRevokedTitle: "This version has been revoked",
    fileRevokedBody: "The market revoked and disabled this version, so it cannot be installed from a file. Wait for a newer release or for the market to lift the revocation.",
    fileRevokedBodyWithReason: (reason) => `The market revoked and disabled this version (${reason}), so it cannot be installed from a file.`,
    manualOff: "Installing turns on “Allow installing from files”; you can turn it off again in the ⋯ menu on the plugin page.",
    manualOn: "“Allow installing from files” is on; you can turn it off in the ⋯ menu on the plugin page.",
    facts: { version: "Version", sha256: "SHA-256", size: "Size", published: "Released" },
    versionChange: (from, to) => `v${from} → v${to}`,
    notes: { title: "What's new", loading: "Loading the release notes…", none: "The author didn't write notes for this version." },
    progress: {
      label: "Install progress",
      download: (received, total) => (total ? `Downloading ${received} of ${total}` : `Downloading ${received}`),
      dependency: (name, step, steps) => `Installing “${name}” it needs first (${step}/${steps})`,
      install: "Checking and installing…",
      start: "Installed, starting…",
    },
    requiredPluginsTitle: "Will also install required plugins",
    requiredPluginsBody: "This plugin depends on the following plugins, which will be installed together:",
    fileRequiredPluginsTitle: "Missing required plugins",
    fileRequiredPluginsBody: "This plugin requires the following plugins before it can run:",
    securityNote: "Once installed it can read and write files, use the network and run programs, and Fuyu doesn't block these one by one. Abilities Fuyu offers, like controlling the computer or reading selected text, work only after you allow them. Only install plugins you trust.",
    cancel: "Cancel",
    notNow: "Not now",
    confirmInstall: "Install",
    confirmTrust: "Trust and install",
    confirmUpdate: "Update",
    confirmKey: "It's the author, update",
    confirmFile: "Install anyway",
    installing: "Installing…",
    restricted: {
      title: "Starts with limited access",
      body: "Fuyu hasn't reviewed it, so its interface loads only after you trust it; until then nothing shows on the island, the desktop or in settings. It can only read and write its own folder, and can't run programs or use your saved keys. It can still go online.",
      disabledHeading: "With limited access, it can't use these:",
      kinds: {
        replaces: "Replacing built-in features",
        provides: "Offering features to other plugins",
        permissions: "Controlling the computer, screenshots and similar",
        windows: "Its own windows and tray cards",
        binaries: "Running the programs it ships with",
        secrets: "Saved keys and accounts",
        hostApis: "Controlling the island, settings and similar",
        nodeApis: "Running programs, other files",
      },
      trustToggle: "Trust it and run without limits",
      trustHint: "Fuyu asks once more in a dialog after installing. Once trusted, its interface loads and it can read and write your files, run programs and use your saved keys. Only check this if you trust where it comes from.",
      confirmTrustInstall: "Trust and install",
    },
  },
  sources: {
    title: "Team sources",
    intro: "A team source lets you install plugins the team signs and publishes itself. Only add a team you know and trust: its plugins are not reviewed by Fuyu, you still confirm each one's permissions before installing, and official plugin names can never be taken over by a team source.",
    official: "Fuyu official market",
    status: { ok: "OK", error: "Error, paused", pending: "Waiting for the first refresh" },
    count: (count) => `${count} ${count === 1 ? "plugin" : "plugins"}`,
    updated: (time) => `Updated ${time}`,
    refresh: "Refresh",
    refreshing: "Refreshing…",
    remove: "Remove",
    removing: "Removing…",
    removeTitle: (name) => `Remove the team source "${name}"?`,
    removeBody: "Its cached index is deleted. Plugins already installed are not uninstalled and are not replaced by another source.",
    removeKeep: (count) => `${count} installed ${count === 1 ? "plugin" : "plugins"} from it will stay but get no more updates; uninstall one first to take it from another source.`,
    removeConfirm: "Remove team source",
    cancel: "Cancel",
    close: "Close",
    add: "Add a team source…",
    ignoredOfficial: (names) => `These names belong to the official market and were ignored: ${names}`,
    ignoredConflict: (name, others) => `${name} is also offered by "${others}"; same-name plugins are not auto-picked, so it is hidden for now`,
    form: {
      title: "Add a team source",
      name: "Name",
      namePlaceholder: "For example the company or team name",
      indexUrl: "Index address (https)",
      indexKey: "Index public key",
      indexKeyHint: "Get it from the team's administrator, not from a link a stranger sent you.",
      revokedUrl: "Revocation list address (https)",
      revocationKey: "Revocation list public key",
      optional: "Optional, fill in both or neither",
      next: "Next: check the key",
      back: "Back",
    },
    confirm: {
      title: "Check this public key",
      fingerprint: "Key fingerprint",
      warning: "Once added, an index signed with this key can list plugins for you. Confirm with the team's administrator, in person or through another channel, that this fingerprint matches before adding.",
      check: "I checked with the team and the fingerprint matches",
      add: "Add team source",
      adding: "Adding…",
    },
    errors: {
      "source-insecure": "The address must start with https://",
      "source-untrusted": "This key already belongs to the official market or another team source",
      "source-duplicate": "This team source is already added",
      "source-unconfirmed": "The key fingerprint is not confirmed yet",
      "bad-signature": "The index signature does not match the key you entered; nothing was added",
      "bad-trust": "The index key and the revocation key cannot be the same key",
      invalid: "The index is not valid (for example it carries official markers); nothing was added",
      network: "Could not reach this address",
      "bad-params": "The name, address or key is malformed, or the name claims to be official",
    },
    reasons: { "bad-signature": "Signature mismatch", invalid: "Invalid content", expired: "Index expired", "bad-trust": "Key clash", network: "Unreachable", "older-serial": "Received an older version" },
  },
  bundles: {
    heading: "Bundles",
    hint: "Plugins that go together, installed in one go",
    count: (count) => `${count} plugins`,
    owned: (owned, total) => `${owned} of ${total} installed`,
    installAll: "Install all",
    installRest: (count) => (count === 1 ? "Install the other one" : `Install the other ${count}`),
    installUsable: (count) => `Install the ${count} available`,
    done: "All installed",
    doneUsable: "Installed what works here",
    title: (name) => `Install the “${name}” bundle?`,
    titleMany: (count) => `Install these ${count} bundles?`,
    willInstall: "Will install",
    disabled: "Installed, turned off",
    warned: "Flagged by the market; install it on its own",
    failed: "Not installed",
    outside: (publishers) => `Some of these are not from the Fuyu team. Publishers: ${publishers}. The market checked their signatures.`,
    fresh: "Some of these versions were listed less than 3 days ago. Fuyu normally waits 3 days before pushing new versions; installing now skips that wait.",
    note: "Afterwards each plugin updates, turns off and uninstalls on its own; no bundle is kept.",
    confirm: (count) => (count === 1 ? "Install 1 plugin" : `Install ${count} plugins`),
    installedResult: (count) => (count === 1 ? "Installed 1 plugin. It is on the plugin page." : `Installed ${count} plugins. They are on the plugin page.`),
    retry: "Retry what failed",
    close: "Done",
  },
  actions: {
    chip: "Actions",
    hint: "An action is a few fixed steps: search the selected text, save it as a to-do, ask AI. You can read every step before installing, and the market reviews each one.",
    count: (count) => (count === 1 ? "1 action" : `${count} actions`),
    empty: "No actions in the market yet",
    noMatch: "No matching actions",
    official: "Official",
    by: (github) => `by @${github}`,
    installed: "Installed",
    other: "You have one with this id",
    off: "Turned off",
    revoked: "Revoked by the market",
    blocked: "Needs a newer Fuyu",
    update: (version) => `Update to ${version}`,
    fresh: "Just listed",
    install: "Install",
    open: "Details",
    kicker: "Action in the market",
    loading: "Reading the action file…",
    loadFailed: "Could not read the action file",
    retry: "Retry",
    steps: "Steps (read-only)",
    surfaces: "Shows up in",
    versions: "Versions",
    version: (version) => `Version ${version}`,
    urgent: "Security fix",
    replaceOther: "You already have an action with this id (from a file or link). Installing swaps it for the reviewed market version.",
    revokedBody: (reason) => `The market revoked this version: ${reason}. It is turned off until the author lists a new version or the market lifts the revocation.`,
    freshBody: "This version was listed less than 3 days ago, so automatic updates still wait. Installing now skips the wait.",
    actionsOff: "The Actions feature is off. Turn it on to install actions.",
    uninstall: "Uninstall",
    installing: "Installing…",
    installedNote: "Installed. Change its shortcut, turn it off or uninstall it on the Actions page. New market versions update it on their own.",
    close: "Close",
  },
};
