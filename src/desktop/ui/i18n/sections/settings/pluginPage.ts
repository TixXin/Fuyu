import { en as enDiagnosis, zhCN as zhDiagnosis, type SettingsPluginDiagnosisText } from "./pluginDiagnosis.ts";
import type { BuiltinMigrationStatusKind } from "./pluginMarket.ts";

export type PluginPageRowLabel = "off" | "failed" | "paused" | "waiting" | "safe" | "unknown" | "bisect" | "starting" | "stopped" | "waitingRuntime" | "dormant";

export type PluginPageDetailTab = "overview" | "settings" | "commands" | "activity" | "diagnosis";

export type PluginPagePlace = "page" | "bar" | "alerts" | "translate" | "settings";

export type SettingsPluginPageText = {
  browseMarket: string;
  moreActions: string;
  menu: {
    installFromFile: string;
    allowFiles: string;
    allowFilesHint: string;
    teamSources: string;
    checkUpdates: string;
    checkingUpdates: string;
    diagnostics: string;
    openFolder: string;
    devDocs: string;
  };
  summary: {
    installed: (count: number) => string;
    running: (count: number) => string;
    off: (count: number) => string;
    attention: (count: number) => string;
    setup: (count: number) => string;
  };
  search: string;
  clearSearch: string;
  filtersLabel: string;
  filters: { all: string; on: string; off: string; attention: string };
  noMatch: (query: string) => string;
  searchMarket: string;
  loading: string;
  footnote: { before: string; link: string; after: string };
  empty: { title: string; body: string; suggested: string; install: string };
  badges: { unreviewed: string; unverified: string; signed: string; setup: string; restricted: string };
  setup: {
    note: (hint: string | null) => string;
    go: string;
    badgeTitle: string;
  };
  installed: {
    done: (name: string) => string;
    updated: (name: string, version: string) => string;
    setup: (hint: string | null) => string;
    dismiss: string;
  };
  bar: {
    title: string;
    summary: (plugins: number, used: number, bar: number) => string;
    clipped: (count: number) => string;
    none: string;
    map: string;
    stale: string;
    expanded: string;
    unmeasured: string;
    cap: string;
    width: (px: number) => string;
    state: { clipped: (px: number) => string; hidden: string; panel: string; idle: string; off: string; unmeasured: string };
    side: { left: string; right: string };
    actions: { left: string; right: string; toLeft: string; toRight: string; hide: string; show: string; settings: string };
  };
  sources: { market: string; official: string; manual: string; local: string };
  places: Record<PluginPagePlace, string>;
  placesLabel: string;
  notices: { label: string; hint: string; muted: string; aria: (name: string) => string; mutedTag: string; mutedTitle: string };
  openPageTitle: (name: string) => string;
  pageOffTitle: string;
  pageRefused: string;
  pageRefusedTitle: string;
  openSettingsTitle: string;
  versions: { localNewer: (version: string) => string; local: (version: string) => string };
  suggest: { title: string; all: (count: number) => string; browse: string; browseHint: string };
  labels: Record<PluginPageRowLabel, string>;
  running: string;
  notes: {
    failed: string;
    paused: (errors: number, seconds: number) => string;
    waitingOff: (name: string) => string;
    waitingStarting: (name: string) => string;
    waitingDown: (name: string) => string;
    waitingUnreachable: (name: string) => string;
    waitingNobody: string;
    requires: (plugins: string) => string;
    requiresItem: (name: string, found: string | null, off: boolean) => string;
    unreachable: (windows: string) => string;
    interfaceHeld: string;
    revoked: string;
    revokedFix: (version: string) => string;
    warned: string;
    held: (version: string) => string;
    heldItem: (what: string, list: string) => string;
    revokedSwitch: string;
    revokedError: (reasons: string) => string;
    trust: (version: string) => string;
    grant: (count: number) => string;
    update: (version: string) => string;
    updateFresh: (version: string) => string;
  };
  actions: {
    restart: string;
    grant: (count: number) => string;
    turnBackOn: string;
    viewLog: string;
    update: string;
    updateNow: string;
    whatsNew: string;
    review: string;
    reviewUpdate: string;
    turnOn: (name: string) => string;
    getRequired: (name: string) => string;
    updateRequired: (name: string) => string;
    diagnostics: string;
    trust: string;
    uninstall: string;
    remove: string;
    settings: string;
    enabled: (name: string) => string;
  };
  devTools: {
    log: string;
    reload: string;
    reloadTitle: string;
    unseen: (count: number) => string;
    title: (name: string) => string;
    sub: string;
    empty: string;
    clear: string;
    close: string;
    refresh: string;
    failed: string;
  };
  banners: {
    restart: string;
    runtimeDownloading: string;
    runtimeDownloadingBody: string;
    runtimeSize: (downloaded: string, total: string) => string;
    runtimeSizeUnknown: (downloaded: string) => string;
    runtimeFailed: string;
    runtimeFailedBody: string;
    runtimeDiskFailed: string;
    runtimeDiskFailedBody: string;
    runtimeOtherFailedBody: string;
    runtimeOffline: {
      importButton: string;
      importing: string;
      pickerTitle: string;
      intro: string;
      fileLabel: string;
      urlsLabel: string;
      sha256Label: string;
      copy: string;
      copied: string;
    };
    retry: string;
    safe: string;
    safeFailures: (count: number) => string;
    safeShift: string;
    safeVariable: string;
    safeMinimal: string;
    leaveSafe: string;
    findCulprit: string;
    howToRemove: string;
    offline: string;
    offlineBody: string;
    mismatch: string;
    mismatchBody: string;
    hostOff: string;
    hostOffBody: string;
    howToTurnOn: string;
    updates: (count: number) => string;
    updatesBody: (names: string) => string;
    autoUpdated: (count: number) => string;
    autoUpdatedBody: (names: string, time: string) => string;
    autoUpdatedShow: string;
    autoUpdatedHide: string;
    autoUpdatedDismiss: string;
    autoUpdatedLoading: string;
    autoUpdatedNoChanges: string;
    autoUpdatePaused: string;
    autoUpdatePausedNetwork: (time: string, source: string | null) => string;
    autoUpdatePausedUnverified: (time: string, source: string | null) => string;
    autoUpdatePausedManual: string;
    roster: {
      missing: (count: number) => string;
      installBody: (names: string) => string;
      installAll: (count: number) => string;
      installing: (current: number, total: number) => string;
      review: (names: string) => string;
      openMarket: string;
      unavailable: (names: string) => string;
      manual: (names: string) => string;
      tooLarge: (names: string) => string;
      dismiss: string;
      failed: string;
      retry: string;
      closeFailed: string;
      settings: (count: number) => string;
      settingsBody: (names: string) => string;
      setAgain: (detail: string) => string;
      held: (detail: string) => string;
      heldSecure: (detail: string) => string;
      nothingWritten: string;
      noAddress: string;
      on: string;
      off: string;
      moveAddresses: string;
      moveAll: string;
      useTheirs: string;
      keepMine: string;
      applying: string;
    };
    problems: (count: number) => string;
    problemsBody: string;
    attention: (count: number) => string;
    attentionBody: string;
    onlyAttention: string;
  };
  migration: {
    title: string;
    summary: string;
    collapse: string;
    expand: (count: number) => string;
    oldPlugin: string;
    switched: string;
    switchedKept: string;
    ready: string;
    readyKept: string;
    getIt: string;
    unlisted: string;
    unknown: string;
    openMarket: string;
    dismiss: string;
  };
  detail: {
    tabs: Record<PluginPageDetailTab, string>;
    diagnosis: SettingsPluginDiagnosisText;
    close: string;
    facts: { version: string; marketVersion: string; source: string; signature: string; publisher: string; id: string };
    signature: {
      verifiedMarket: (keyId: string | null) => string;
      verifiedAuthor: (keyId: string | null) => string;
      unverifiedMissing: string;
      unverifiedMismatch: string;
    };
    where: string;
    openOnIsland: string;
    addToDesktop: string;
    addedToDesktop: string;
    addToDesktopTitle: (name: string) => string;
    newerThanMarket: (local: string, market: string) => string;
    technical: string;
    noSettings: string;
    settingsOff: string;
    commandsEmpty: string;
    noShortcut: string;
    change: string;
    set: string;
    conflict: string;
    run: string;
    running: string;
    ran: string;
    runFailed: (reason: string) => string;
    runNotHandled: string;
    runBlocked: Record<"offline" | "off" | "notRunning", string>;
    shortcutsBefore: string;
    shortcutsLink: string;
    shortcutsAfter: string;
    windows: string;
    lastError: string;
    noErrors: string;
    copy: string;
    copied: string;
    restartPlugin: string;
    activityNote: string;
    access: {
      heading: string;
      since: (version: string, date: string) => string;
      loading: string;
      offline: string;
      failed: string;
      empty: string;
      kinds: Record<"services" | "network" | "files" | "programs", string>;
      notRecorded: string;
      fresh: string;
      undeclared: string;
      modes: Record<"read" | "write", string>;
      folder: string;
      times: (count: number) => string;
      dropped: (count: number) => string;
      note: string;
      freshSince: (version: string) => string;
      blocked: string;
    };
    trust: {
      restrictedNote: string;
      trustedNote: string;
      trust: string;
      untrust: string;
    };
    viewInMarket: string;
    uninstall: string;
    uninstallPrompt: (name: string) => string;
    uninstallNote: string;
    removeData: string;
    cancel: string;
    confirmUninstall: string;
    uninstalling: string;
    remove: string;
    removePrompt: (name: string) => string;
    removeNote: string;
    removeNoteFile: string;
    confirmRemove: string;
    removing: string;
    dependents: {
      disableTitle: (name: string) => string;
      disableIntro: (name: string) => string;
      requiredOnDisable: string;
      enhancedOnDisable: string;
      requiredOnUninstall: string;
      enhancedOnUninstall: string;
      alsoDisableRequired: (count: number) => string;
      confirmDisable: string;
      confirmDisableAll: string;
      disabling: string;
      offTag: string;
    };
  };
  takeover: {
    title: string;
    meta: (count: number) => string;
    activePlugin: (name: string) => string;
    activeBuiltin: (name: string) => string;
    activeNone: string;
    builtinLabel: (name: string) => string;
    builtinFallback: string;
    conflict: string;
    inUse: string;
    disabled: string;
    restricted: string;
    unmanaged: string;
    use: string;
    restoreBuiltin: string;
    switching: string;
  };
  diagnostics: {
    engine: string;
    engineNote: string;
    states: { connecting: string; open: string; reconnecting: string; failed: string; closed: string };
    processDetail: (pid: number, node: string) => string;
    hostOff: string;
    heapInside: (js: string, external: string | null) => string;
    details: string;
    hideDetails: string;
    cpuCol: string;
    cpuColTitle: string;
    cpuTiny: string;
    heapCol: string;
    heapColTitle: string;
    heapTiny: string;
    heapDeltaTitle: (delta: string) => string;
    bisectTitle: string;
    bisectIntro: string;
    bisectStart: string;
    bisectNone: string;
    allModules: string;
    allModulesMeta: (plugins: number, builtins: number) => string;
    filters: { all: string; plugins: string; builtins: string; issues: string };
    searchPlaceholder: string;
    noMatches: string;
    name: string;
    kindPlugin: string;
    kindBuiltin: string;
    kindDev: string;
    showAll: (count: number) => string;
    showLess: string;
    openPluginTitle: string;
    openBuiltinTitle: string;
    resourceBreakdown: (timers: number, listeners: number, services: number, clients: number) => string;
    footnote: string;
    self: {
      title: string;
      note: string;
      live: string;
      paused: string;
      cpu: string;
      cpuTitle: (cores: number, wholeMachine: string) => string;
      verdict: Record<"normal" | "high" | "veryHigh", string>;
      verdictNote: Record<"normal" | "high" | "veryHigh", string>;
      devNote: string;
      openHeaviest: (name: string) => string;
      restart: string;
      findCulprit: string;
      normalLine: string;
      memory: string;
      memoryTitle: string;
      memoryTitleMac: string;
      measuring: string;
      unavailable: string;
      main: string;
      mainNote: string;
      history: string;
      range: (low: string, high: string) => string;
      trend: Record<"steady" | "rising" | "falling" | "wavy", string>;
      chartLabel: (now: string, trend: string) => string;
      reference: string;
      referenceMac: string;
    };
  };
  hub: {
    listLabel: string;
    search: string;
    noSettingsGroup: string;
    stagedGroup: string;
    back: string;
    off: string;
    safe: string;
    openDetail: string;
    empty: string;
    hostOff: string;
    openPlugins: string;
  };
  stagedMigration: {
    heading: string;
    headingActive: string;
    status: (builtinName: string, kind?: BuiltinMigrationStatusKind) => string;
    manage: string;
    manageTitle: (builtinName: string) => string;
    detailNote: (builtinName: string, kind?: BuiltinMigrationStatusKind) => string;
  };
};

export const zhCN: SettingsPluginPageText = {
  browseMarket: "浏览插件市场",
  moreActions: "更多操作",
  menu: {
    installFromFile: "从文件安装…",
    allowFiles: "允许从文件安装插件",
    allowFilesHint: "关掉后，双击 .fuyu 文件也不会弹出安装",
    teamSources: "团队源…",
    checkUpdates: "检查插件更新",
    checkingUpdates: "正在检查…",
    diagnostics: "内存监控",
    openFolder: "打开插件文件夹",
    devDocs: "插件开发文档",
  },
  summary: {
    installed: (count) => `装了 ${count} 个插件`,
    running: (count) => `${count} 个在运行`,
    off: (count) => `${count} 个已停用`,
    attention: (count) => `${count} 个要处理`,
    setup: (count) => `${count} 个待设置`,
  },
  search: "搜索已装的插件",
  clearSearch: "清除搜索",
  filtersLabel: "筛选",
  filters: { all: "全部", on: "已启用", off: "已停用", attention: "需处理" },
  noMatch: (query) => `没有和「${query}」匹配的已装插件。`,
  searchMarket: "去市场搜",
  loading: "正在读取已装的插件…",
  footnote: { before: "浮屿自带的功能（待办、音乐、剪贴板……）不算插件，在", link: "「概览」", after: "里开关。" },
  empty: {
    title: "还没有装插件",
    body: "插件给岛加新本事：看天气、收 GitHub 提醒、订阅新闻……都在插件市场里，点一下就装。",
    suggested: "可以先试试这些",
    install: "安装",
  },
  badges: { unreviewed: "未经审核", unverified: "未验证", signed: "已验签", setup: "待设置", restricted: "受限运行" },
  setup: {
    note: (hint) => (hint ? `还差一步：${hint}` : "还差一步：设置好才能用"),
    go: "去设置",
    badgeTitle: "这个插件还差一步设置，点这里去设置",
  },
  installed: {
    done: (name) => `已安装「${name}」`,
    updated: (name, version) => `「${name}」已更新到 v${version}`,
    setup: (hint) => (hint ? `还差一步：${hint}` : "还差一步：设置好才能用"),
    dismiss: "关闭提示",
  },
  bar: {
    title: "收起的岛上的插件",
    summary: (plugins, used, bar) => `${plugins} 个插件共占 ${used} px，收起的岛现在 ${bar} px`,
    clipped: (count) => `有 ${count} 项放不下`,
    none: "现在没有插件显示在收起的岛上",
    map: "收起的岛示意图，按实际比例",
    stale: "岛现在展开着，图上是它上次收起时量到的。",
    expanded: "岛现在展开着，收起后这里会画出每一项的位置和宽度。",
    unmeasured: "还没从岛那里拿到数据，下面只列出要用收起的岛的插件。",
    cap: "收起的岛已经撑到现在允许的最宽。浮屿自己的内容先占位置，剩下的不够时，插件项的右端会被裁掉。可以拖收起的岛的左右边缘，或者在「岛 → 位置与尺寸」调大「宽度微调」，把它拉长到显示器放得下为止；也可以把不常看的拿下来，或者在插件自己的设置里让它显示得短一些。",
    width: (px) => `${px} px`,
    state: {
      clipped: (px) => `放不下，右端被裁掉 ${px} px`,
      hidden: "你把它从收起的岛上拿掉了",
      panel: "在「+N」小面板里",
      idle: "插件现在没有要显示的内容",
      off: "插件没在运行",
      unmeasured: "还没量到",
    },
    side: { left: "左侧", right: "右侧" },
    actions: { left: "往左移", right: "往右移", toLeft: "换到左侧", toRight: "换到右侧", hide: "不在收起的岛上显示", show: "放回收起的岛", settings: "打开设置" },
  },
  sources: { market: "插件市场", official: "插件市场", manual: "从文件安装", local: "从文件夹加载" },
  places: { page: "岛上页面", bar: "收起的岛", alerts: "岛上提醒", translate: "快捷翻译里", settings: "有设置" },
  placesLabel: "在岛上的位置",
  notices: {
    label: "岛上提醒",
    hint: "它的提醒会在岛上弹出，岛关着时改发系统通知。关掉后两种都不弹，插件照常运行，别的插件不受影响。",
    muted: "已静音，它的提醒不在岛上弹出，也不发系统通知。",
    aria: (name) => `${name} 的岛上提醒`,
    mutedTag: "提醒已静音",
    mutedTitle: "它的岛上提醒关掉了，在插件详情里可以打开",
  },
  openPageTitle: (name) => `展开岛，切到「${name}」这一页`,
  pageOffTitle: "插件开着时才能在岛上打开",
  pageRefused: "现在没有岛上页面",
  pageRefusedTitle: "它可能在自己的设置里关掉了岛上页面",
  openSettingsTitle: "打开这个插件的设置",
  versions: { localNewer: (version) => `本地版本 v${version}（比市场新）`, local: (version) => `v${version}（本地）` },
  suggest: { title: "还可以装这些", all: (count) => `全部 ${count} 个 ›`, browse: "浏览插件市场", browseHint: "按分类看全部插件" },
  labels: {
    off: "已停用",
    failed: "启动失败",
    paused: "已暂停",
    waiting: "等待中",
    safe: "安全模式下没启动",
    unknown: "状态未知",
    bisect: "排查中临时停用",
    starting: "正在启动",
    stopped: "没在运行",
    waitingRuntime: "等运行环境",
    dormant: "还没用到，没有加载",
  },
  running: "运行中",
  notes: {
    failed: "它没能启动，多半是插件自己的问题。先重启它试试；还不行就更新或卸载，也可以把日志发给作者",
    paused: (errors, seconds) => `${seconds} 秒内出错 ${errors} 次，浮屿先把它停了。下次启动浮屿会再试，也可以现在重新启用`,
    waitingOff: (name) => `要用「${name}」，但它现在关着`,
    waitingStarting: (name) => `在等「${name}」准备好，一般几秒就好。一直这样的话，重启浮屿试试`,
    waitingDown: (name) => `「${name}」出错停下了，这个插件只能等着。重启浮屿会重新启动它`,
    waitingUnreachable: (name) => `当前隔离模式下用不了「${name}」提供的这项服务`,
    waitingNobody: "要用另一个插件提供的功能，现在还没有插件提供它",
    requires: (plugins) => `要和${plugins}一起用`,
    requiresItem: (name, found, off) => (off ? `「${name}」（现在关着）` : found ? `「${name}」（装的 v${found} 不合适）` : `「${name}」（还没装）`),
    unreachable: (windows) => `界面文件（${windows}）不在浮屿能读的文件夹里，这部分界面不会显示`,
    interfaceHeld: "你还没信任它，所以浮屿不加载它的界面，岛上、桌面和设置里都看不到。信任后才加载界面",
    revoked: "市场撤销了这个版本，它不能再打开，建议卸载",
    revokedFix: (version) => `市场撤销了当前版本，已有修复版 v${version}，看看再更新`,
    warned: "市场对这个版本发出了提醒，插件照常运行",
    held: (version) => `新版本 v${version} 会做更多事，需要你确认后再更新`,
    heldItem: (what, list) => `${what}：${list}`,
    revokedSwitch: "市场撤销了这个版本，不能打开",
    revokedError: (reasons) => `市场撤销了这个版本，不能打开：${reasons}`,
    trust: (version) => `作者换了签名密钥，新版本 v${version} 要你确认是本人后才更新`,
    grant: (count) => `还有 ${count} 项能力等你允许，没允许前这部分功能用不了`,
    update: (version) => `有新版本 v${version}`,
    updateFresh: (version) => `v${version} 刚上架，3 天后自动更新`,
  },
  actions: {
    restart: "重启",
    grant: (count) => (count > 1 ? "一键允许…" : "允许…"),
    turnBackOn: "重新启用",
    viewLog: "查看日志",
    update: "更新",
    updateNow: "现在更新",
    whatsNew: "看更新内容",
    review: "查看",
    reviewUpdate: "看看再更新",
    turnOn: (name) => `打开「${name}」`,
    getRequired: (name) => `去装「${name}」`,
    updateRequired: (name) => `去更新「${name}」`,
    diagnostics: "看看原因",
    trust: "去信任…",
    uninstall: "卸载…",
    remove: "从浮屿移除…",
    settings: "设置",
    enabled: (name) => `启用「${name}」`,
  },
  devTools: {
    log: "日志",
    reload: "重新加载",
    reloadTitle: "不用重新构建，让浮屿把这个开发中的插件再加载一次",
    unseen: (count) => `有 ${count} 条没看过的错误`,
    title: (name) => `「${name}」的开发日志`,
    sub: "插件进程和各窗口里打的日志、报错和状态，最近 200 条",
    empty: "还没有日志。插件打 console.log 或报错后会出现在这里。",
    clear: "清空",
    close: "关闭",
    refresh: "刷新",
    failed: "读不到开发日志",
  },
  banners: {
    restart: "重启浮屿",
    runtimeDownloading: "正在准备插件运行环境",
    runtimeDownloadingBody: "这台电脑上没有合适的 Node.js，浮屿把它下载到自己的数据目录，只下一次。下完插件会自动启动。",
    runtimeSize: (downloaded, total) => `${downloaded} / ${total} MB`,
    runtimeSizeUnknown: (downloaded) => `${downloaded} MB`,
    runtimeFailed: "没能下载插件运行环境",
    runtimeFailedBody: "下载走系统代理；网络好了点「重试」，不用重启浮屿。",
    runtimeDiskFailed: "插件运行环境没能存进数据文件夹",
    runtimeDiskFailedBody: "常见原因是杀毒软件正在扫描刚下载的文件，或拦下了写入。稍等一会儿点「重试」；一直不行就把浮屿的数据文件夹（默认是用户目录下的 .fuyu）加进安全软件的信任列表。不需要用管理员身份运行浮屿。",
    runtimeOtherFailedBody: "也可以自己安装 Node.js 22.15 或更新的版本，装好后点「重试」。",
    runtimeOffline: {
      importButton: "从文件导入…",
      importing: "正在校验并导入…",
      pickerTitle: "选择官方 Node.js 压缩包",
      intro: "没联网？在有网的电脑上下载下面这个官方压缩包，拷过来后点「从文件导入…」：",
      fileLabel: "文件名",
      urlsLabel: "下载地址",
      sha256Label: "SHA-256",
      copy: "复制",
      copied: "已复制",
    },
    retry: "重试",
    safe: "安全模式：你装的插件这次没有启动",
    safeFailures: (count) => `插件连续 ${count} 次没能正常跑满 1 分钟，浮屿这次先不启动你装的插件。安全模式下正常运行 1 分钟后，下次启动就恢复。`,
    safeShift: "启动时按住了 Shift，这次先不启动你装的插件。下次正常启动就恢复。",
    safeVariable: "这次是用启动参数打开的安全模式，要去掉那个参数再重启浮屿才会退出。",
    safeMinimal: "这次连一部分自带功能也没有启动。",
    leaveSafe: "退出安全模式",
    findCulprit: "找出是哪个插件",
    howToRemove: "怎么去掉启动参数？",
    offline: "插件进程连不上，正在重连…",
    offlineBody: "下面是上次看到的状态，开关暂时不能用。重连一直不成功的话，重启浮屿试试。",
    mismatch: "插件进程连不上",
    mismatchBody: "浮屿和插件进程的版本对不上，重启浮屿试试。",
    hostOff: "插件功能被启动参数关掉了",
    hostOffBody: "你装的插件这次都不会运行，设置和数据都还在。去掉那个启动参数、重启浮屿就恢复。",
    howToTurnOn: "怎么打开？",
    updates: (count) => `${count} 个插件有新版本`,
    updatesBody: (names) => `${names}。官方插件平时会自动更新，刚上架的版本等 3 天。`,
    autoUpdated: (count) => `已自动更新 ${count} 个插件`,
    autoUpdatedBody: (names, time) => `${names}。更新于 ${time}。`,
    autoUpdatedShow: "看看改了什么",
    autoUpdatedHide: "收起",
    autoUpdatedDismiss: "知道了",
    autoUpdatedLoading: "正在读取更新记录…",
    autoUpdatedNoChanges: "这几版没有写更新记录。",
    autoUpdatePaused: "插件自动更新已暂停",
    autoUpdatePausedNetwork: (time, source) => `从 ${time} 起一直没能更新${source ? `「${source}」的` : "官方市场的"}撤销名单，没法确认新版本有没有被撤回。`,
    autoUpdatePausedUnverified: (time, source) => `${source ? `「${source}」的` : "官方市场的"}撤销名单从 ${time} 起没有通过验证，没法确认新版本有没有被撤回。`,
    autoUpdatePausedManual: "名单恢复后会自动继续，手动更新不受影响。",
    roster: {
      missing: (count) => `另一台设备上还装了 ${count} 个插件`,
      installBody: (names) => `${names} 可以从市场装上，装好后设置和开关跟那边一样。`,
      installAll: (count) => (count === 1 ? "装上" : `全部装上（${count}）`),
      installing: (current, total) => `正在安装 ${current}/${total}…`,
      review: (names) => `${names} 要先看过它的权限再装。`,
      openMarket: "去市场看看",
      unavailable: (names) => `${names} 在市场里找不到，或者这台设备装不了。`,
      manual: (names) => `${names} 是从文件安装的，不会同步，要用安装包自己再装一次。`,
      tooLarge: (names) => `${names} 的设置太大，没有带过来，装好后要重新设置。`,
      dismiss: "不用了",
      failed: "有的没装上或没改成",
      retry: "重试",
      closeFailed: "知道了",
      settings: (count) => `${count} 个插件的设置和另一台设备上的不一样`,
      settingsBody: (names) => `${names}。可以换成那边的设置，也可以保留这台设备上的；换设置时有的插件会重启一次。`,
      setAgain: (detail) => `这些要在这台电脑上重新设置：${detail}。`,
      held: (detail) => `这些插件在这台电脑上存着密钥，换设置时先保留本机的服务器地址：${detail}。地址也换掉的话，密钥会发往新地址。`,
      heldSecure: (detail) => `这些插件在这台电脑上存着密钥，换设置时先保留本机的加密设置：${detail}。换成那边的话，密钥可能不加密就发出去，或不再核对服务器的身份。`,
      nothingWritten: "（为了不让密钥配错服务器，这次一个都没写；更新插件，或在插件设置里手动改）",
      noAddress: "（没填）",
      on: "开",
      off: "关",
      moveAddresses: "地址也一起换",
      moveAll: "这些也一起换",
      useTheirs: "用那边的设置",
      keepMine: "保留本机的",
      applying: "正在应用…",
    },
    problems: (count) => `${count} 个插件出了问题`,
    problemsBody: "每个插件的处理按钮在下面那一行上。",
    attention: (count) => `${count} 个插件等你处理`,
    attentionBody: "要你确认的更新、在等别的功能、被市场撤销的插件，处理按钮都在各自那一行上。",
    onlyAttention: "只看需处理的",
  },
  migration: {
    title: "旧插件要换成新版",
    summary: "浮屿换了一套新的插件系统，旧插件不会再运行。官方插件都出了新版，原来的设置已经带过来了。",
    collapse: "收起",
    expand: (count) => `展开 ${count} 项`,
    oldPlugin: "旧版插件",
    switched: "已换成新版",
    switchedKept: "已换成新版，原来的设置带过来了",
    ready: "新版在市场里",
    readyKept: "新版在市场里，设置已经备好",
    getIt: "去安装",
    unlisted: "插件市场里没有对应的新版",
    unknown: "旧版已停用，可以去插件市场找新版",
    openMarket: "去插件市场",
    dismiss: "知道了，不再提示",
  },
  detail: {
    tabs: { overview: "概览", settings: "设置", commands: "命令与快捷键", activity: "运行情况", diagnosis: "诊断" },
    diagnosis: zhDiagnosis,
    close: "关闭",
    facts: { version: "版本", marketVersion: "市场上", source: "来源", signature: "签名", publisher: "发布者", id: "标识" },
    signature: {
      verifiedMarket: (keyId) => (keyId ? `浮屿签名 · ${keyId}` : "浮屿签名"),
      verifiedAuthor: (keyId) => (keyId ? `作者签名 · ${keyId}` : "作者签名"),
      unverifiedMissing: "未验证（无签名）",
      unverifiedMismatch: "未验证（签名不匹配）",
    },
    where: "出现在",
    openOnIsland: "在岛上打开",
    addToDesktop: "放到桌面",
    addedToDesktop: "已在桌面",
    addToDesktopTitle: (name) => `把「${name}」添加到桌面组件画布`,
    newerThanMarket: (local, market) => `这个版本是从文件装的，比市场上的 v${market} 新。文件没经过市场核对，所以名字旁边没有官方对勾。市场上出了比 v${local} 更新的版本时，插件页这一行会提示你更新。`,
    technical: "细节",
    noSettings: "这个插件没有可以改的设置。",
    settingsOff: "插件运行时，这里才会显示它自己的设置（如果有的话）。",
    commandsEmpty: "这个插件没有登记命令。",
    noShortcut: "没设快捷键",
    change: "改",
    set: "设置",
    conflict: "和别的快捷键冲突",
    run: "运行",
    running: "正在运行…",
    ran: "已运行",
    runFailed: (reason) => `没运行成功：${reason}`,
    runNotHandled: "插件没有接上这个命令，要等插件更新",
    runBlocked: { offline: "插件进程没连上，暂时不能运行命令。", off: "插件关着，打开它才能运行命令。", notRunning: "插件现在没在运行，等它运行起来才能运行命令。" },
    shortcutsBefore: "所有插件的快捷键也在",
    shortcutsLink: "「快捷键」",
    shortcutsAfter: "页里。",
    windows: "独立窗口",
    lastError: "最近一次出错",
    noErrors: "这次启动以来没有出过错。",
    copy: "复制",
    copied: "已复制",
    restartPlugin: "重启插件",
    activityNote: "CPU 是近似值：只算登记过的回调（事件、定时器、启动）的同步部分。",
    access: {
      heading: "访问记录",
      since: (version, date) => `${version} · ${date} 起`,
      loading: "正在读取…",
      offline: "插件进程没连上，暂时看不到访问记录。",
      failed: "没读到访问记录，稍后再打开看看。",
      empty: "这个版本还没看到它访问什么。",
      kinds: { services: "调过的服务", network: "连过的地址", files: "自己目录以外的文件", programs: "运行过的程序" },
      notRecorded: "当前的 Node 版本记不到这一类，需要 Node 24.20 或 25.8 以上。",
      fresh: "新",
      undeclared: "没声明",
      modes: { read: "读", write: "写" },
      folder: "整个文件夹",
      times: (count) => `${count} 次`,
      dropped: (count) => `另有 ${count} 条没有记下`,
      note: "这是插件运行时被看到做过的事，只记不拦，不代表它只会做这些。",
      freshSince: (version) => `标「新」的是 ${version} 时没有出现过的。`,
      blocked: "它在受限的插件进程里运行，这里列出的文件和程序都被拦下了，没有真的读写或运行。",
    },
    trust: {
      restrictedNote: "这个插件没有经过浮屿审核，所以在受限的插件进程里运行：只能读写自己的文件夹，不能运行程序，也不能用密钥、独立窗口、MCP 工具这类能力。它的界面也没有加载，信任后才加载界面。被拦下的操作在「运行情况」的访问记录里。",
      trustedNote: "你信任了这个插件：它和浮屿同权运行，能读写你的文件、运行程序。它没有经过市场审核。",
      trust: "信任它…",
      untrust: "取消信任，放回受限运行",
    },
    viewInMarket: "在市场查看",
    uninstall: "卸载",
    uninstallPrompt: (name) => `卸载「${name}」？`,
    uninstallNote: "插件马上移除。",
    removeData: "同时删除它的数据（设置、缓存）",
    cancel: "取消",
    confirmUninstall: "卸载",
    uninstalling: "正在卸载…",
    remove: "从浮屿移除",
    removePrompt: (name) => `从浮屿移除「${name}」？`,
    removeNote: "只删掉这条登记，不会删除插件文件夹；再次运行 fuyu-plugin dev 会重新出现。",
    removeNoteFile: "只从 plugins.yml 删掉这条登记，不会删除插件文件夹。",
    confirmRemove: "移除",
    removing: "正在移除…",
    dependents: {
      disableTitle: (name) => `停用「${name}」？`,
      disableIntro: (name) => `还有其他已启用的插件依赖「${name}」：`,
      requiredOnDisable: "以下插件强依赖它，停用后会停止运行：",
      enhancedOnDisable: "以下插件借助它提供增强功能，停用后照常运行但会少掉这部分功能：",
      requiredOnUninstall: "以下插件强依赖它，卸载后将无法运行：",
      enhancedOnUninstall: "以下插件借助它提供增强功能，卸载后照常运行但会少掉这部分功能：",
      alsoDisableRequired: (count) => `同时停用受影响的 ${count} 个强依赖插件`,
      confirmDisable: "仍然停用",
      confirmDisableAll: "一并停用",
      disabling: "正在停用…",
      offTag: "已停用",
    },
  },
  takeover: {
    title: "服务接管",
    meta: (count) => `${count} 项内置服务`,
    activePlugin: (name) => `当前：${name}`,
    activeBuiltin: (name) => `当前：内置（${name}）`,
    activeNone: "当前：无提供者",
    builtinLabel: (name) => `内置 · ${name}`,
    builtinFallback: "内置服务",
    conflict: "多个候选已启用",
    inUse: "接管中",
    disabled: "已停用",
    restricted: "受限模式（不可接管）",
    unmanaged: "开发插件",
    use: "切换为此项",
    restoreBuiltin: "恢复内置",
    switching: "切换中…",
  },
  diagnostics: {
    engine: "插件引擎",
    engineNote: "插件和内置模块的后台都跑在这里",
    states: { connecting: "正在连接", open: "正常运行", reconnecting: "重连中", failed: "连不上", closed: "已断开" },
    processDetail: (pid, node) => `进程 ${pid} · Node ${node}`,
    hostOff: "插件功能被启动参数关掉了，这次没有插件进程。",
    heapInside: (js, external) => (external ? `其中 JS 数据 ${js}，堆外数据 ${external}` : `其中 JS 数据 ${js}`),
    details: "详细信息",
    hideDetails: "收起详细信息",
    cpuCol: "CPU 占比",
    cpuColTitle: "这个模块用的 CPU 时间占全部模块的多少",
    cpuTiny: "< 1%",
    heapCol: "内存（估算）",
    heapColTitle: "插件自己的数据占的内存，抽样估算。不含插件引擎本身和界面显示，所以加起来比插件引擎那块小；很小的插件误差大",
    heapTiny: "< 0.1 MB",
    heapDeltaTitle: (delta) => `近 1 分钟持续增长 ${delta}`,
    bisectTitle: "找出出问题的插件",
    bisectIntro: "不知道是哪个插件让浮屿变卡或出错？每步临时停用一半，几步就能找到，不改你的设置。",
    bisectStart: "开始排查",
    bisectNone: "装了插件才能排查。",
    allModules: "各模块占用",
    allModulesMeta: (plugins, builtins) => `已装 ${plugins} 个插件 · ${builtins} 个内置模块 · 点一行看详情`,
    filters: { all: "全部", plugins: "已装插件", builtins: "内置模块", issues: "异常" },
    searchPlaceholder: "搜索模块名称或 ID…",
    noMatches: "没有匹配的模块。",
    name: "名称",
    kindPlugin: "插件",
    kindBuiltin: "内置",
    kindDev: "开发",
    showAll: (count) => `显示全部 ${count} 个`,
    showLess: "收起",
    openPluginTitle: "打开该插件的活动详情",
    openBuiltinTitle: "打开该内置模块的设置页",
    resourceBreakdown: (timers, listeners, services, clients) => `定时器 ${timers} · 监听器 ${listeners} · 服务 ${services} · 界面文件 ${clients}`,
    footnote: "CPU 占比按各模块登记的回调用时算；内存是 V8 抽样估算的插件自身数据，不含插件引擎本身和界面显示。点插件行打开它的运行情况；内置模块的开关在各自的设置页。",
    self: {
      title: "浮屿现在占多少",
      note: "主程序 + 插件引擎 · 每 2 秒刷新",
      live: "实时",
      paused: "暂停",
      cpu: "CPU",
      cpuTitle: (cores, wholeMachine) => `按一个核算，100% 是占满一个核。任务管理器按全部 ${cores} 个核算，相当于 ${wholeMachine}。`,
      verdict: { normal: "占用正常", high: "占用偏高", veryHigh: "占用明显偏高" },
      verdictNote: {
        normal: "和正式版平时差不多，不用管它。",
        high: "比平时高一些，可以看看下面哪个插件占得多。",
        veryHigh: "比平时高很多。可以停用最占内存的插件，或者重启浮屿。",
      },
      devNote: "这是开发版，占用比正式版大得多，这个判断仅供参考。",
      openHeaviest: (name) => `查看「${name}」`,
      restart: "重启浮屿",
      findCulprit: "找出问题插件",
      normalLine: "正常上限",
      memory: "内存",
      memoryTitle: "主程序和插件引擎的内存加起来，和任务管理器「内存」一栏的算法一样。",
      memoryTitleMac: "主程序和插件引擎的内存加起来，和活动监视器「内存」一栏的算法一样。",
      measuring: "正在测",
      unavailable: "读不到浮屿的进程信息。",
      main: "主程序",
      mainNote: "窗口、快捷键、剪贴板这些功能",
      history: "最近 2 分钟",
      range: (low, high) => `最低 ${low} · 最高 ${high}`,
      trend: { steady: "平稳", rising: "持续上涨", falling: "回落", wavy: "有波动" },
      chartLabel: (now, trend) => `最近 2 分钟的内存走势，现在 ${now}，${trend}`,
      reference: "这里算的是浮屿主程序和插件引擎。界面显示交给系统的网页组件，不算在内，所以会比任务管理器里浮屿那一组小。参考：Windows 正式包主程序一般 35–65 MB，插件引擎几十 MB，装的插件越多越大；开发版会大得多。明显更高或者一直在涨，看下面哪个模块占得多，或者重启浮屿。",
      referenceMac: "这里算的是浮屿主程序和插件引擎。界面显示交给系统的 WebKit 组件，不算在内，所以会比活动监视器里浮屿那几项加起来小。参考：Mac 正式包主程序约 90 MB，插件引擎几十 MB，装的插件越多越大；开发版会大得多。明显更高或者一直在涨，看下面哪个模块占得多，或者重启浮屿。",
    },
  },
  hub: {
    listLabel: "已安装的插件",
    search: "搜索插件",
    noSettingsGroup: "没有设置项",
    stagedGroup: "暂由内置功能运行",
    back: "返回插件列表",
    off: "插件已停用，启用后设置才会生效。",
    safe: "安全模式下你装的插件这次没有启动。插件自己的设置页是插件的代码，要等它启动才能打开；退出安全模式（上方横幅）后就能改。",
    openDetail: "在插件页打开详情",
    empty: "还没有装插件，装了之后它们的设置都会集中在这里。",
    hostOff: "插件进程没在运行，暂时看不到插件的设置。",
    openPlugins: "去插件页",
  },
  stagedMigration: {
    heading: "已提前准备（暂由内置功能运行）",
    headingActive: "暂由内置功能运行",
    status: (builtinName, kind = "ready") => {
      if (kind === "preparing") return `正在准备，暂由内置${builtinName}运行`;
      if (kind === "invalid") return `校验失败，暂由内置${builtinName}运行`;
      if (kind === "rolledBack") return `已回滚，暂由内置${builtinName}运行`;
      if (kind === "waiting") return `等待中，暂由内置${builtinName}运行`;
      return `已准备好，暂由内置${builtinName}运行`;
    },
    manage: "管理",
    manageTitle: (builtinName) => `前往内置「${builtinName}」设置`,
    detailNote: (builtinName, kind = "ready") => {
      if (kind === "preparing") return `新版插件包正在准备与校验中，当前功能与设置仍由浮屿内置${builtinName}负责。`;
      if (kind === "invalid") return `新版插件包或数据校验未通过，已保持由浮屿内置${builtinName}负责当前功能与设置。`;
      if (kind === "rolledBack") return `新版插件启动未完成并已自动回滚，当前功能与设置仍由浮屿内置${builtinName}负责。`;
      if (kind === "waiting") return `正在等待切换条件就绪，当前功能与设置仍由浮屿内置${builtinName}负责。`;
      return `新版插件包已提前下载准备好，当前功能与设置仍由浮屿内置${builtinName}负责。`;
    },
  },
};

export const en: SettingsPluginPageText = {
  browseMarket: "Browse the market",
  moreActions: "More actions",
  menu: {
    installFromFile: "Install from file…",
    allowFiles: "Allow installing from files",
    allowFilesHint: "When off, double-clicking a .fuyu file won't offer to install it",
    teamSources: "Team sources…",
    checkUpdates: "Check for plugin updates",
    checkingUpdates: "Checking…",
    diagnostics: "Memory monitor",
    openFolder: "Open plugins folder",
    devDocs: "Plugin developer docs",
  },
  summary: {
    installed: (count) => `${count} ${count === 1 ? "plugin" : "plugins"} installed`,
    running: (count) => `${count} running`,
    off: (count) => `${count} off`,
    attention: (count) => `${count} need${count === 1 ? "s" : ""} you`,
    setup: (count) => `${count} need${count === 1 ? "s" : ""} setup`,
  },
  search: "Search installed plugins",
  clearSearch: "Clear search",
  filtersLabel: "Filter",
  filters: { all: "All", on: "On", off: "Off", attention: "Needs you" },
  noMatch: (query) => `No installed plugin matches “${query}”.`,
  searchMarket: "Search the market",
  loading: "Loading installed plugins…",
  footnote: { before: "Built-in features (to-dos, music, clipboard…) aren't plugins; turn them on or off in ", link: "Overview", after: "." },
  empty: {
    title: "No plugins yet",
    body: "Plugins teach the island new tricks: weather, GitHub alerts, news feeds… They're all in the plugin market, one click to install.",
    suggested: "A few to start with",
    install: "Install",
  },
  badges: { unreviewed: "Unreviewed", unverified: "Unverified", signed: "Signed", setup: "Needs setup", restricted: "Restricted" },
  setup: {
    note: (hint) => (hint ? `One more step: ${hint}` : "One more step: it needs setting up before it works"),
    go: "Set up",
    badgeTitle: "This plugin still needs one setting. Click to set it up",
  },
  installed: {
    done: (name) => `Installed ${name}`,
    updated: (name, version) => `${name} updated to v${version}`,
    setup: (hint) => (hint ? `One more step: ${hint}` : "One more step: it needs setting up before it works"),
    dismiss: "Dismiss",
  },
  bar: {
    title: "Plugins on the collapsed bar",
    summary: (plugins, used, bar) => `${plugins} plugin${plugins === 1 ? "" : "s"} take${plugins === 1 ? "s" : ""} ${used} px of a ${bar} px bar`,
    clipped: (count) => `${count} item${count === 1 ? " doesn't" : "s don't"} fit`,
    none: "No plugin is showing on the collapsed bar right now",
    map: "The collapsed bar, drawn to scale",
    stale: "The island is open, so this is what it measured when it was last collapsed.",
    expanded: "The island is open. Once it collapses, each item's position and width are drawn here.",
    unmeasured: "The island hasn't answered yet, so this only lists the plugins that use the collapsed bar.",
    cap: "The collapsed bar is already as wide as it may grow right now. Fuyu's own content takes its room first; when the rest isn't enough, plugin items are cut off on the right. Drag the bar's sides, or raise Collapsed island width in Island → Position and size, to stretch it as far as your display fits. You can also take off the ones you rarely read, or make a plugin show less in its own settings.",
    width: (px) => `${px} px`,
    state: {
      clipped: (px) => `Doesn't fit: ${px} px cut off on the right`,
      hidden: "You took it off the collapsed bar",
      panel: "Behind +N",
      idle: "The plugin has nothing to show right now",
      off: "The plugin isn't running",
      unmeasured: "Not measured yet",
    },
    side: { left: "Left side", right: "Right side" },
    actions: { left: "Move left", right: "Move right", toLeft: "Move to the left side", toRight: "Move to the right side", hide: "Don't show on the bar", show: "Put back on the bar", settings: "Open settings" },
  },
  sources: { market: "Plugin market", official: "Plugin market", manual: "Installed from a file", local: "Loaded from a folder" },
  places: { page: "Island page", bar: "Collapsed bar", alerts: "Island alerts", translate: "In Quick translate", settings: "Has settings" },
  placesLabel: "Where it shows up on the island",
  notices: {
    label: "Island alerts",
    hint: "Its alerts pop up on the island, or as system notifications while the island is closed. Turning this off stops both: the plugin keeps running and other plugins aren't affected.",
    muted: "Muted: its alerts don't pop up on the island or as system notifications.",
    aria: (name) => `Island alerts from ${name}`,
    mutedTag: "Alerts muted",
    mutedTitle: "Its island alerts are off. Turn them back on in the plugin's details.",
  },
  openPageTitle: (name) => `Expand the island and switch to “${name}”`,
  pageOffTitle: "Turn the plugin on to open it on the island",
  pageRefused: "No island page right now",
  pageRefusedTitle: "Its island page may be off in the plugin's own settings",
  openSettingsTitle: "Open this plugin's settings",
  versions: { localNewer: (version) => `Local version v${version} (newer than the market)`, local: (version) => `v${version} (local)` },
  suggest: { title: "More to try", all: (count) => `All ${count} ›`, browse: "Browse the plugin market", browseHint: "See every plugin by category" },
  labels: {
    off: "Off",
    failed: "Failed to start",
    paused: "Paused",
    waiting: "Waiting",
    safe: "Held by safe mode",
    unknown: "Status unknown",
    bisect: "Off while troubleshooting",
    starting: "Starting",
    stopped: "Not running",
    waitingRuntime: "Waiting for runtime",
    dormant: "Not needed yet, not loaded",
  },
  running: "Running",
  notes: {
    failed: "It couldn't start, most likely because of a problem in the plugin itself. Try restarting it first; if that doesn't help, update or uninstall it, or send the log to its author",
    paused: (errors, seconds) => `${errors} errors within ${seconds} s, so Fuyu paused it. It is tried again the next time Fuyu starts, or you can turn it back on now`,
    waitingOff: (name) => `Needs ${name}, which is turned off`,
    waitingStarting: (name) => `Waiting for ${name} to be ready, usually a few seconds. If it stays like this, try restarting Fuyu`,
    waitingDown: (name) => `${name} stopped after an error, so this plugin is waiting. Restarting Fuyu starts it again`,
    waitingUnreachable: (name) => `Can't use this service from ${name} in its current isolated mode`,
    waitingNobody: "Needs a feature from another plugin, and no plugin offers it yet",
    requires: (plugins) => `Works together with ${plugins}`,
    requiresItem: (name, found, off) => (off ? `${name} (turned off)` : found ? `${name} (v${found} installed doesn't fit)` : `${name} (not installed)`),
    unreachable: (windows) => `Its window files (${windows}) are outside the folders Fuyu can read, so those parts won't show`,
    interfaceHeld: "You haven't trusted it yet, so Fuyu doesn't load its interface: nothing shows on the island, the desktop or in settings. The interface loads once you trust it",
    revoked: "The market revoked this version; it can't be turned on again, and uninstalling is recommended",
    revokedFix: (version) => `This version was revoked, and fix v${version} is available — review before updating`,
    warned: "The market flagged this version; the plugin keeps running",
    held: (version) => `v${version} does more than this version, so it waits for you to confirm the update`,
    heldItem: (what, list) => `${what}: ${list}`,
    revokedSwitch: "The market revoked this version, so it can't be turned on",
    revokedError: (reasons) => `The market revoked this version, so it can't be turned on: ${reasons}`,
    trust: (version) => `The author changed their signing key; confirm it's really them before v${version} installs`,
    grant: (count) => (count === 1 ? "1 ability is waiting for your permission; that part won't work until you allow it" : `${count} abilities are waiting for your permission; those parts won't work until you allow them`),
    update: (version) => `v${version} is available`,
    updateFresh: (version) => `v${version} just landed; it auto-updates in 3 days`,
  },
  actions: {
    restart: "Restart",
    grant: (count) => (count > 1 ? "Allow all…" : "Allow…"),
    turnBackOn: "Turn back on",
    viewLog: "View log",
    update: "Update",
    updateNow: "Update now",
    whatsNew: "What's new",
    review: "Review",
    reviewUpdate: "Review update",
    turnOn: (name) => `Turn on ${name}`,
    getRequired: (name) => `Get ${name}`,
    updateRequired: (name) => `Update ${name}`,
    diagnostics: "See why",
    trust: "Trust…",
    uninstall: "Uninstall…",
    remove: "Remove from Fuyu…",
    settings: "Settings",
    enabled: (name) => `Enable ${name}`,
  },
  devTools: {
    log: "Log",
    reload: "Reload",
    reloadTitle: "Load this development plugin again without rebuilding it",
    unseen: (count) => (count === 1 ? "1 error you haven't seen" : `${count} errors you haven't seen`),
    title: (name) => `Development log of ${name}`,
    sub: "Logs, errors and states from the plugin process and its windows, the latest 200",
    empty: "No log yet. Lines show up here once the plugin calls console.log or hits an error.",
    clear: "Clear",
    close: "Close",
    refresh: "Refresh",
    failed: "Couldn't read the development log",
  },
  banners: {
    restart: "Restart Fuyu",
    runtimeDownloading: "Setting up the plugin runtime",
    runtimeDownloadingBody: "No suitable Node.js on this computer. Fuyu downloads one into its own data folder, just once. Plugins start automatically when it's done.",
    runtimeSize: (downloaded, total) => `${downloaded} / ${total} MB`,
    runtimeSizeUnknown: (downloaded) => `${downloaded} MB`,
    runtimeFailed: "Couldn't download the plugin runtime",
    runtimeFailedBody: "Downloads use the system proxy; retry once you're online, no restart needed.",
    runtimeDiskFailed: "Couldn't save the plugin runtime to the data folder",
    runtimeDiskFailedBody: "Usually an antivirus is still scanning the downloaded file or blocked the write. Wait a moment and retry; if it keeps failing, add Fuyu's data folder (.fuyu in your user folder by default) to your security software's trusted list. There's no need to run Fuyu as administrator.",
    runtimeOtherFailedBody: "You can also install Node.js 22.15 or newer yourself, then retry.",
    runtimeOffline: {
      importButton: "Import from file…",
      importing: "Verifying and importing…",
      pickerTitle: "Select official Node.js archive",
      intro: "Offline? Download this official archive on a computer with internet, copy it over, and click “Import from file…”:",
      fileLabel: "File name",
      urlsLabel: "Download URLs",
      sha256Label: "SHA-256",
      copy: "Copy",
      copied: "Copied",
    },
    retry: "Retry",
    safe: "Safe mode: your plugins didn't start this time",
    safeFailures: (count) => `Plugins failed to run for a full minute ${count} times in a row, so Fuyu didn't start your plugins this time. After a minute of normal running in safe mode, the next launch is back to normal.`,
    safeShift: "Shift was held at launch, so your plugins didn't start this time. The next normal launch is back to normal.",
    safeVariable: "Safe mode was turned on with a launch option; remove it and restart Fuyu to leave.",
    safeMinimal: "Some built-in features were held back too.",
    leaveSafe: "Leave safe mode",
    findCulprit: "Find the culprit",
    howToRemove: "How do I remove it?",
    offline: "Can't reach the plugin process, reconnecting…",
    offlineBody: "Showing the last known state; switches are unavailable for now. If it keeps failing, restart Fuyu.",
    mismatch: "Can't reach the plugin process",
    mismatchBody: "Fuyu and the plugin process don't match versions; try restarting Fuyu.",
    hostOff: "Plugins are turned off by a launch option",
    hostOffBody: "None of your plugins run this time; their settings and data are kept. Remove the launch option and restart Fuyu.",
    howToTurnOn: "How to turn it back on?",
    updates: (count) => `${count} ${count === 1 ? "plugin has an update" : "plugins have updates"}`,
    updatesBody: (names) => `${names}. Official plugins update automatically; brand-new versions wait 3 days.`,
    autoUpdated: (count) => `${count} ${count === 1 ? "plugin was" : "plugins were"} updated automatically`,
    autoUpdatedBody: (names, time) => `${names}. Updated ${time}.`,
    autoUpdatedShow: "What changed",
    autoUpdatedHide: "Hide",
    autoUpdatedDismiss: "Got it",
    autoUpdatedLoading: "Loading the changelog…",
    autoUpdatedNoChanges: "No changelog for these versions.",
    autoUpdatePaused: "Automatic plugin updates are paused",
    autoUpdatePausedNetwork: (time, source) => `The revocation list of ${source ?? "the official market"} has been out of reach since ${time}, so new versions can't be checked for recalls.`,
    autoUpdatePausedUnverified: (time, source) => `The revocation list of ${source ?? "the official market"} has failed verification since ${time}, so new versions can't be checked for recalls.`,
    autoUpdatePausedManual: "Updates resume once the list is back. You can still update by hand.",
    roster: {
      missing: (count) => `${count} more ${count === 1 ? "plugin is" : "plugins are"} installed on another device`,
      installBody: (names) => `${names} can be installed from the market, with the same settings and on/off state as over there.`,
      installAll: (count) => (count === 1 ? "Install" : `Install all (${count})`),
      installing: (current, total) => `Installing ${current}/${total}…`,
      review: (names) => `${names}: review what it can do before installing.`,
      openMarket: "Open in the market",
      unavailable: (names) => `${names}: not in the market, or can't be installed on this device.`,
      manual: (names) => `${names}: installed from a file, so it doesn't sync. Install it again from its package.`,
      tooLarge: (names) => `${names}: the settings were too large to bring over, so set it up again after installing.`,
      dismiss: "No thanks",
      failed: "Some of it didn't go through",
      retry: "Try again",
      closeFailed: "Got it",
      settings: (count) => `${count} ${count === 1 ? "plugin has" : "plugins have"} different settings on another device`,
      settingsBody: (names) => `${names}. Take the settings from over there or keep the ones on this device; some plugins restart once when their settings are replaced.`,
      setAgain: (detail) => `Set these again on this computer: ${detail}.`,
      held: (detail) => `These plugins have keys stored on this computer, so their server addresses here are kept: ${detail}. If you change the addresses too, the keys will be sent to the new ones.`,
      heldSecure: (detail) => `These plugins have keys stored on this computer, so their encryption settings here are kept: ${detail}. With the ones from over there, the keys may be sent unencrypted or without checking who the server is.`,
      nothingWritten: " (none of these were written, so the key is not paired with the wrong server; update the plugin or change them in its settings)",
      noAddress: "(not set)",
      on: "on",
      off: "off",
      moveAddresses: "Change addresses too",
      moveAll: "Change these too",
      useTheirs: "Use those settings",
      keepMine: "Keep mine",
      applying: "Applying…",
    },
    problems: (count) => `${count} ${count === 1 ? "plugin ran" : "plugins ran"} into problems`,
    problemsBody: "Fix buttons are on each row below.",
    attention: (count) => `${count} ${count === 1 ? "plugin needs" : "plugins need"} you`,
    attentionBody: "Updates to confirm, plugins waiting for a feature and plugins the market revoked each have their buttons on their own row.",
    onlyAttention: "Show only these",
  },
  migration: {
    title: "Your old plugins need new versions",
    summary: "Fuyu moved to a new plugin system and old plugins no longer run. Official plugins have new versions and your settings have been carried over.",
    collapse: "Collapse",
    expand: (count) => `Show ${count}`,
    oldPlugin: "Old plugin",
    switched: "Switched to the new version",
    switchedKept: "Switched to the new version; settings carried over",
    ready: "New version is in the market",
    readyKept: "New version is in the market; settings are ready",
    getIt: "Get it",
    unlisted: "No matching new version in the market",
    unknown: "Old version retired; look for a new one in the market",
    openMarket: "Open market",
    dismiss: "Got it, don't show again",
  },
  detail: {
    tabs: { overview: "Overview", settings: "Settings", commands: "Commands & shortcuts", activity: "Activity", diagnosis: "Diagnosis" },
    diagnosis: enDiagnosis,
    close: "Close",
    facts: { version: "Version", marketVersion: "In the market", source: "Source", signature: "Signature", publisher: "Publisher", id: "ID" },
    signature: {
      verifiedMarket: (keyId) => (keyId ? `Fuyu key · ${keyId}` : "Fuyu key"),
      verifiedAuthor: (keyId) => (keyId ? `Author key · ${keyId}` : "Author key"),
      unverifiedMissing: "Unverified (unsigned)",
      unverifiedMismatch: "Unverified (signature mismatch)",
    },
    where: "Shows up in",
    openOnIsland: "Open on the island",
    addToDesktop: "Pin to desktop",
    addedToDesktop: "On desktop",
    addToDesktopTitle: (name) => `Pin “${name}” to your desktop widget canvas`,
    newerThanMarket: (local, market) => `This version was installed from a file and is newer than v${market} in the market. Files aren't checked by the market, so there is no official check mark. When the market has something newer than v${local}, this plugin's row will offer the update.`,
    technical: "Details",
    noSettings: "This plugin has no settings.",
    settingsOff: "Its own settings show up here while the plugin is running, if it has any.",
    commandsEmpty: "This plugin has no commands.",
    noShortcut: "No shortcut",
    change: "Change",
    set: "Set",
    conflict: "Conflicts with another shortcut",
    run: "Run",
    running: "Running…",
    ran: "Done",
    runFailed: (reason) => `Couldn't run: ${reason}`,
    runNotHandled: "the plugin doesn't handle this command yet; it needs an update",
    runBlocked: { offline: "The plugin process isn't connected, so commands can't run right now.", off: "The plugin is off. Turn it on to run its commands.", notRunning: "The plugin isn't running right now. Commands can run once it starts." },
    shortcutsBefore: "All plugin shortcuts are also on the ",
    shortcutsLink: "Shortcuts",
    shortcutsAfter: " page.",
    windows: "Separate windows",
    lastError: "Last error",
    noErrors: "No errors since Fuyu started.",
    copy: "Copy",
    copied: "Copied",
    restartPlugin: "Restart plugin",
    activityNote: "CPU is approximate: only the synchronous part of registered callbacks (events, timers, startup).",
    access: {
      heading: "Access record",
      since: (version, date) => `${version} · since ${date}`,
      loading: "Reading…",
      offline: "The plugin process is not connected, so the access record is not available.",
      failed: "Could not read the access record. Try again later.",
      empty: "Nothing seen for this version yet.",
      kinds: { services: "Services called", network: "Addresses connected to", files: "Files outside its folders", programs: "Programs run" },
      notRecorded: "This Node version cannot record this kind; it needs Node 24.20 or 25.8 and later.",
      fresh: "New",
      undeclared: "Undeclared",
      modes: { read: "read", write: "write" },
      folder: "whole folder",
      times: (count) => `${count} ${count === 1 ? "time" : "times"}`,
      dropped: (count) => `${count} more not recorded`,
      note: "What the plugin was seen doing while it ran. It is recorded, not blocked, and it is not a promise of everything the plugin may do.",
      freshSince: (version) => `"New" marks what was not seen in ${version}.`,
      blocked: "It runs in the restricted plugin process, so the files and programs listed here were blocked, not actually used.",
    },
    trust: {
      restrictedNote: "Fuyu has not reviewed this plugin, so it runs in the restricted plugin process: it can read and write only its own folders, cannot run programs, and cannot use secrets, plugin windows or MCP tools. Its interface is not loaded either; it loads once you trust it. What was blocked shows in the access record under Activity.",
      trustedNote: "You trust this plugin: it runs with the same rights as Fuyu and can read and write your files and run programs. It was not reviewed by the market.",
      trust: "Trust it…",
      untrust: "Stop trusting it, run it restricted",
    },
    viewInMarket: "View in market",
    uninstall: "Uninstall",
    uninstallPrompt: (name) => `Uninstall “${name}”?`,
    uninstallNote: "The plugin is removed right away.",
    removeData: "Also delete its data (settings, cache)",
    cancel: "Cancel",
    confirmUninstall: "Uninstall",
    uninstalling: "Uninstalling…",
    remove: "Remove from Fuyu",
    removePrompt: (name) => `Remove “${name}” from Fuyu?`,
    removeNote: "Only its registration is removed; the plugin folder stays. Running fuyu-plugin dev again brings it back.",
    removeNoteFile: "Only its entry in plugins.yml is removed; the plugin folder stays.",
    confirmRemove: "Remove",
    removing: "Removing…",
    dependents: {
      disableTitle: (name) => `Turn off "${name}"?`,
      disableIntro: (name) => `Other enabled plugins depend on "${name}":`,
      requiredOnDisable: "These plugins require it and will stop running:",
      enhancedOnDisable: "These plugins enhance it and will keep running with fewer features:",
      requiredOnUninstall: "These plugins require it and will not be able to run:",
      enhancedOnUninstall: "These plugins enhance it and will keep running with fewer features:",
      alsoDisableRequired: (count) => `Also turn off the ${count} affected required plugin${count === 1 ? "" : "s"}`,
      confirmDisable: "Turn off anyway",
      confirmDisableAll: "Turn off together",
      disabling: "Turning off…",
      offTag: "Off",
    },
  },
  takeover: {
    title: "Service takeovers",
    meta: (count) => `${count} ${count === 1 ? "service" : "services"}`,
    activePlugin: (name) => `Active: ${name}`,
    activeBuiltin: (name) => `Active: Built-in (${name})`,
    activeNone: "Active: None",
    builtinLabel: (name) => `Built-in · ${name}`,
    builtinFallback: "Built-in",
    conflict: "Multiple candidates enabled",
    inUse: "Active",
    disabled: "Off",
    restricted: "Restricted (cannot replace)",
    unmanaged: "Dev plugin",
    use: "Use",
    restoreBuiltin: "Restore built-in",
    switching: "Switching…",
  },
  diagnostics: {
    engine: "Plugin engine",
    engineNote: "Plugins and built-in modules run their background work here",
    states: { connecting: "Connecting", open: "Running", reconnecting: "Reconnecting", failed: "Can't connect", closed: "Disconnected" },
    processDetail: (pid, node) => `Process ${pid} · Node ${node}`,
    hostOff: "Plugins are turned off by a launch option, so there's no plugin process this time.",
    heapInside: (js, external) => (external ? `JS data ${js}, off-heap data ${external}` : `JS data ${js}`),
    details: "Details",
    hideDetails: "Hide details",
    cpuCol: "CPU share",
    cpuColTitle: "How much of all modules' CPU time this module used",
    cpuTiny: "< 1%",
    heapCol: "Memory (est.)",
    heapColTitle: "Memory held by the plugin's own data, estimated by sampling. It leaves out the plugin engine itself and the interface, so these add up to less than the plugin engine; small plugins have large error",
    heapTiny: "< 0.1 MB",
    heapDeltaTitle: (delta) => `Grew by ${delta} over the last minute`,
    bisectTitle: "Find a misbehaving plugin",
    bisectIntro: "Not sure which plugin slows Fuyu down? Turn off half at a time to find it in a few steps. Your settings stay as they are.",
    bisectStart: "Start",
    bisectNone: "Install a plugin first to troubleshoot.",
    allModules: "Usage by module",
    allModulesMeta: (plugins, builtins) => `${plugins} plugins · ${builtins} built-in modules · click a row for details`,
    filters: { all: "All", plugins: "Plugins", builtins: "Built-ins", issues: "Issues" },
    searchPlaceholder: "Search module name or ID…",
    noMatches: "No matching modules.",
    name: "Name",
    kindPlugin: "Plugin",
    kindBuiltin: "Built-in",
    kindDev: "Dev",
    showAll: (count) => `Show all ${count}`,
    showLess: "Show less",
    openPluginTitle: "Open this plugin's activity details",
    openBuiltinTitle: "Open this built-in module's settings",
    resourceBreakdown: (timers, listeners, services, clients) => `Timers ${timers} · Listeners ${listeners} · Services ${services} · UI files ${clients}`,
    footnote: "CPU share is based on the time each module's registered callbacks take; memory is a V8 sampling estimate of the plugin's own data and leaves out the plugin engine itself and the interface. Click a plugin row to open its activity; built-in modules are switched on their own settings pages.",
    self: {
      title: "Fuyu's footprint",
      note: "Main program + plugin engine · every 2s",
      live: "Live",
      paused: "Paused",
      cpu: "CPU",
      cpuTitle: (cores, wholeMachine) => `Counted against one core: 100% means one core fully busy. Task Manager counts all ${cores} cores, which makes this ${wholeMachine}.`,
      verdict: { normal: "Normal", high: "A bit high", veryHigh: "Much higher than usual" },
      verdictNote: {
        normal: "About what the release build usually uses. Nothing to do.",
        high: "Higher than usual. See which plugin below uses the most.",
        veryHigh: "Much higher than usual. Turn off the plugin that uses the most, or restart Fuyu.",
      },
      devNote: "This is a dev build, which uses far more than the release, so take this as a rough guide.",
      openHeaviest: (name) => `View ${name}`,
      restart: "Restart Fuyu",
      findCulprit: "Find the culprit",
      normalLine: "Normal limit",
      memory: "Memory",
      memoryTitle: "The main program's and plugin engine's private working sets added up; the same measure as Task Manager's Memory column.",
      memoryTitleMac: "The main program's and plugin engine's phys_footprint added up; the same measure as Activity Monitor's Memory column.",
      measuring: "Measuring",
      unavailable: "Couldn't read Fuyu's processes.",
      main: "Main program",
      mainNote: "Windows, shortcuts, clipboard and the like",
      history: "Last 2 minutes",
      range: (low, high) => `Low ${low} · High ${high}`,
      trend: { steady: "Steady", rising: "Climbing", falling: "Coming down", wavy: "Up and down" },
      chartLabel: (now, trend) => `Memory over the last 2 minutes, now ${now}, ${trend.toLowerCase()}`,
      reference: "This counts Fuyu's main program and plugin engine. Drawing the interface is left to the system's web component and isn't counted, so it reads lower than Fuyu's group in Task Manager. For comparison: in the Windows release the main program usually takes 35–65 MB and the plugin engine a few dozen MB, more with more plugins; dev builds take much more. If it is much higher or keeps growing, look for the module that uses the most below, or restart Fuyu.",
      referenceMac: "This counts Fuyu's main program and plugin engine. Drawing the interface is left to the system's WebKit component and isn't counted, so it reads lower than Fuyu's entries in Activity Monitor added up. For comparison: in the Mac release the main program takes about 90 MB and the plugin engine a few dozen MB, more with more plugins; dev builds take much more. If it is much higher or keeps growing, look for the module that uses the most below, or restart Fuyu.",
    },
  },
  hub: {
    listLabel: "Installed plugins",
    search: "Search plugins",
    noSettingsGroup: "No settings",
    stagedGroup: "Run by built-in features for now",
    back: "Back to plugins",
    off: "This plugin is off. Its settings take effect once you turn it on.",
    safe: "Your plugins didn't start this time because of safe mode. A plugin's own settings page is the plugin's code, so it opens only once the plugin runs; leave safe mode (banner above) to change them.",
    openDetail: "Open in Plugins",
    empty: "No plugins installed yet. Once you install some, their settings all show up here.",
    hostOff: "The plugin process isn't running, so plugin settings can't be shown right now.",
    openPlugins: "Go to Plugins",
  },
  stagedMigration: {
    heading: "Prepared (run by built-in features for now)",
    headingActive: "Run by built-in features for now",
    status: (builtinName, kind = "ready") => {
      if (kind === "preparing") return `Preparing; run by built-in ${builtinName} for now`;
      if (kind === "invalid") return `Verification failed; run by built-in ${builtinName} for now`;
      if (kind === "rolledBack") return `Rolled back; run by built-in ${builtinName} for now`;
      if (kind === "waiting") return `Waiting; run by built-in ${builtinName} for now`;
      return `Ready; run by built-in ${builtinName} for now`;
    },
    manage: "Manage",
    manageTitle: (builtinName) => `Open built-in ${builtinName} settings`,
    detailNote: (builtinName, kind = "ready") => {
      if (kind === "preparing") return `The standalone plugin package is being prepared and verified, while the built-in ${builtinName} still runs this feature and holds its settings for now.`;
      if (kind === "invalid") return `Verification of the standalone plugin package or data failed, so the built-in ${builtinName} continues to run this feature and hold its settings.`;
      if (kind === "rolledBack") return `The standalone plugin rolled back automatically, so the built-in ${builtinName} continues to run this feature and hold its settings.`;
      if (kind === "waiting") return `Waiting for the switchover to complete, while the built-in ${builtinName} still runs this feature and holds its settings for now.`;
      return `The standalone plugin package is downloaded and ready, while the built-in ${builtinName} still runs this feature and holds its settings for now.`;
    },
  },
};
