export type SettingsProjectText = {
  title: string;
  appName: string;
  versionChip: (version: string) => string;
  description: string;
  updateSettingsTitle: string;
  linksTitle: string;
  helpTitle: string;
  systemTitle: string;
  hero: {
    stable: string;
    beta: string;
    devTag: string;
    devIsland: string;
    idle: string;
    checking: string;
    latest: string;
    available: (version: string) => string;
    downloading: string;
    ready: (version: string) => string;
    installing: string;
    done: string;
    error: string;
    installError: string;
  };
  guide: string;
  guideHint: string;
  guideAction: string;
  whatsNewGuideAction: string;
  tips: string;
  tipsHint: string;
  usage: string;
  usageHint: string;
  usageNow: (cpu: string, memory: string) => string;
  usageAction: string;
  resetAll: string;
  resetAllHint: string;
  resetAllConfirm: string;
  resetAllCancel: string;
  resetAllAction: string;
  quit: string;
  quitHint: string;
  quitHintMac: string;
  quitAction: string;
  website: string;
  websiteHint: string;
  releases: string;
  releasesHint: string;
  issues: string;
  issuesHint: string;
  star: string;
  starHint: string;
  latestRelease: string;
  latestReleaseHint: string;
  openFailed: string;
  colophon: (version: string) => string;
  diagnostics: {
    title: string; hint: string; preview: string; copy: string; copied: string;
    copyFailed: string; loadFailed: string; close: string;
    version: string; system: string; architecture: string; channel: string;
    autoCheck: string; interval: string; lastCheck: string; stage: string;
    workbuddyCredits: string; enabled: string; disabled: string;
  };
  community: {
    title: string;
    loading: string;
    failed: string;
    retry: string;
    openPage: string;
    empty: string;
    openLink: string;
    copyNumber: string;
    copied: string;
    copyFailed: string;
    number: (number: string) => string;
    validUntil: (date: string) => string;
    expired: string;
    imageFailed: string;
    scanHint: (app: string) => string;
    qrAlt: (name: string) => string;
    zoom: (name: string) => string;
    zoomHint: string;
    reloadImage: string;
    savedAt: (time: string) => string;
    imageSavedAt: (time: string) => string;
    viewerHint: (app: string) => string;
    copyImage: string;
    imageCopied: string;
    imageCopyFailed: string;
    close: string;
    prev: string;
    next: string;
    position: (index: number, total: number) => string;
    platforms: Record<"wechat" | "qq" | "discord" | "telegram" | "other", string>;
  };
  update: {
    title: string;
    retry: string;
    recheck: string;
    versionLabel: (version: string) => string;
    check: string;
    checking: string;
    upToDate: string;
    available: (version: string) => string;
    download: string;
    portableDownload: string;
    portableHint: string;
    downloading: (percent: number) => string;
    downloadingUnknown: string;
    installing: string;
    done: string;
    restartStalled: string;
    restartStalledHint: string;
    restartNow: string;
    error: string;
    errorDetail: (reason: string) => string;
    notesTitle: (version: string) => string;
    notesShow: string;
    notesHide: string;
    unavailable: string;
    manualOnly: string;
    storeUpdates: string;
    storeUpdatesHint: string;
    channel: string;
    channelStable: string;
    channelBeta: string;
    channelStableHint: string;
    channelBetaHint: string;
    openPage: string;
    openPageHint: string;
    skip: string;
    unskip: string;
    skipHint: string;
    skipped: (version: string) => string;
    autoTitle: string;
    autoCheck: string;
    autoCheckHint: string;
    checkFrequency: string;
    checkFrequencyHint: string;
    frequencyHours: (hours: number) => string;
    reminderMode: string;
    reminderHint: string;
    reminderBadge: string;
    reminderNotification: string;
    autoUpdate: string;
    autoUpdateHint: string;
    autoUpdateOff: string;
    autoUpdateDownload: string;
    autoUpdateInstall: string;
    readyHint: string;
    readyIdleHint: string;
    downloadSource: (source: string) => string;
    installNow: string;
    nextCheck: (time: string) => string;
    retryCheck: (time: string) => string;
    schedulePaused: string;
    offline: string;
    pendingCheck: string;
    notificationUnavailable: string;
    notificationTitle: string;
    notificationBody: (version: string) => string;
    lastChecked: (time: string) => string;
    neverChecked: string;
    islandReminder: (version: string) => string;
    rollback: {
      rowTitle: string;
      rowHintPrevious: (version: string, time: string) => string;
      rowHintGeneric: string;
      quickAction: (version: string) => string;
      otherVersions: string;
      hideVersions: string;
      pickVersion: string;
      pickAction: string;
      rollbackTo: (version: string) => string;
      confirmTitle: (from: string, to: string) => string;
      skipNotice: (version: string) => string;
      lostSettings: (version: string) => string;
      lostSetting: Record<"screenshotHistory" | "titleOnly" | "presets" | "notFullscreen" | "pluginEngine" | "tuckChoices", string>;
      notFullscreenGone: string;
      lostSettingsComeBack: string;
      restoreBackup: (time: string) => string;
      restoreBackupHint: string;
      switchStable: string;
      switchStableHint: string;
      startAction: string;
      rollbackAnywayAction: string;
      devNotice: string;
      portableHint: (version: string) => string;
      portableDownload: (version: string) => string;
      downloading: (percent: number) => string;
      downloadingUnknown: string;
      installing: string;
      done: string;
      restartStalled: string;
      restartStalledHint: string;
      error: string;
      stableSuffix: string;
    };
  };
};

export const zhCN: SettingsProjectText = {
  title: "关于浮屿",
  appName: "浮屿",
  versionChip: (version) => `v${version}`,
  description: "在屏幕顶部集中待办、剪贴板、音乐、快捷翻译、AI 状态和消息提醒。",
  updateSettingsTitle: "更新设置",
  linksTitle: "链接",
  helpTitle: "帮助",
  systemTitle: "重置与退出",
  hero: {
    stable: "稳定版",
    beta: "测试版",
    devTag: "DEV 开发版",
    devIsland: "开发版 · 不自动更新",
    idle: "还没检查更新",
    checking: "正在检查更新…",
    latest: "已是最新",
    available: (version) => `有新版本 v${version}`,
    downloading: "正在下载更新",
    ready: (version) => `v${version} 已下载`,
    installing: "正在安装",
    done: "更新完成，重启后生效",
    error: "检查更新失败",
    installError: "安装更新失败",
  },
  guide: "新手引导",
  guideHint: "第一次启动时打开的那个窗口：语言、形态与外观、功能开关，或重看当前版本的更新引导。",
  guideAction: "打开",
  whatsNewGuideAction: "版本更新引导",
  tips: "在岛上显示小贴士",
  tipsHint: "偶尔在收起的岛上提一句你可能还不知道的用法：一天最多一条，每条最多出两三次，点 ✓ 的不再出现。岛上的小贴士也能直接点铃铛关掉。",
  usage: "内存监控",
  usageHint: "浮屿主程序和插件引擎一共占的 CPU 和内存。",
  usageNow: (cpu, memory) => `现在：CPU ${cpu}· 内存 ${memory}`,
  usageAction: "打开",
  resetAll: "重置所有设置",
  resetAllHint: "外观、行为和各功能的设置恢复默认。待办、笔记、邮箱、插件、密钥、样式预设和界面语言都保留。",
  resetAllConfirm: "确认重置",
  resetAllCancel: "取消",
  resetAllAction: "重置",
  quit: "退出浮屿",
  quitHint: "和托盘菜单里的「退出」一样；要再打开，从开始菜单或桌面快捷方式启动。",
  quitHintMac: "和菜单栏图标菜单里的「退出」一样；要再打开，从「应用程序」文件夹或启动台打开。",
  quitAction: "退出",
  website: "官网",
  websiteHint: "fuyu.tix.xin：功能介绍和下载",
  releases: "版本历史",
  releasesHint: "在官网查看每个版本的更新说明和下载",
  issues: "反馈与社区",
  issuesHint: "到官网社区反馈问题、交流想法",
  star: "觉得浮屿还不错？",
  starHint: "去 GitHub 给浮屿一颗 Star",
  latestRelease: "查看最新版本",
  latestReleaseHint: "看看浮屿又长了什么新本领",
  openFailed: "暂时没能打开浏览器，请再试一次。",
  colophon: (version) => `浮屿${version ? ` v${version}` : ""} · 以 AGPL-3.0 开源 · 用 Tauri 和 React 构建`,
  diagnostics: {
    title: "诊断信息", hint: "预览并复制应用版本、系统和更新状态，便于反馈问题。",
    preview: "预览", copy: "复制诊断信息", copied: "已复制", copyFailed: "复制失败，请重试。",
    loadFailed: "无法读取系统信息，请重试。", close: "收起",
    version: "应用版本", system: "操作系统", architecture: "架构", channel: "更新通道",
    autoCheck: "自动检查", interval: "检查频率", lastCheck: "上次成功检查", stage: "更新状态",
    workbuddyCredits: "WorkBuddy 可用积分", enabled: "开启", disabled: "关闭",
  },
  community: {
    title: "交流群",
    loading: "正在读取群列表…",
    failed: "读不到群列表，可能是网络不通。",
    retry: "重试",
    openPage: "去网页看",
    empty: "暂时没有交流群。",
    openLink: "打开链接",
    copyNumber: "复制群号",
    copied: "已复制",
    copyFailed: "复制失败",
    number: (number) => `群号 ${number}`,
    validUntil: (date) => `有效期到 ${date}`,
    expired: "二维码已过期，正在换新的，过一两天再来看。",
    imageFailed: "二维码图片加载不出来，可能是网络不通。",
    scanHint: (app) => `用${app}扫一扫加入`,
    qrAlt: (name) => `${name}的二维码`,
    zoom: (name) => `放大${name}的二维码`,
    zoomHint: "点击放大",
    reloadImage: "重新加载",
    savedAt: (time) => `现在连不上，先显示上次读到的。上次更新于 ${time}`,
    imageSavedAt: (time) => `二维码上次更新于 ${time}`,
    viewerHint: (app) => `用手机${app}扫一扫加入；手机不在手边，可以复制图片发到电脑版${app}里识别`,
    copyImage: "复制图片",
    imageCopied: "已复制图片",
    imageCopyFailed: "复制图片失败",
    close: "关闭",
    prev: "上一个群",
    next: "下一个群",
    position: (index, total) => `${index} / ${total}`,
    platforms: { wechat: "微信", qq: "QQ", discord: "Discord", telegram: "Telegram", other: "其他" },
  },
  update: {
    title: "检查更新",
    retry: "重试",
    recheck: "重新检查",
    versionLabel: (version) => `当前版本 v${version}`,
    check: "检查",
    checking: "正在检查更新…",
    upToDate: "已是最新版本",
    available: (version) => `发现新版本 v${version}`,
    download: "下载并安装",
    portableDownload: "下载便携版",
    portableHint: "便携版不会自动更新：退出浮屿，把新压缩包里 Fuyu 文件夹中的文件覆盖到程序文件夹，data 文件夹不用动。",
    downloading: (percent) => `正在下载 ${percent}%`,
    downloadingUnknown: "正在下载…",
    installing: "正在安装…",
    done: "更新完成，浮屿正在重启…",
    restartStalled: "更新已装好，但浮屿没有自动重启",
    restartStalledHint: "请手动重启浮屿，重启后用上新版本",
    restartNow: "立即重启",
    error: "请稍后再试，或到官网手动下载。",
    errorDetail: (reason) => `原因：${reason}`,
    notesTitle: (version) => `v${version} 更新内容`,
    notesShow: "展开",
    notesHide: "收起",
    unavailable: "这里不能应用内更新，请到 Release 页手动下载。",
    manualOnly: "需要手动更新",
    storeUpdates: "由 Microsoft Store 更新",
    storeUpdatesHint: "这是商店版，新版本由 Microsoft Store 自动安装。",
    channel: "更新通道",
    channelStable: "稳定版",
    channelBeta: "测试版（beta）",
    channelStableHint: "只接收正式版本",
    channelBetaHint: "提前体验新功能，也会收到正式版本；可能不太稳定",
    openPage: "检查更新",
    openPageHint: "在「更新」页检查新版本、选择更新通道",
    skip: "跳过这个版本",
    unskip: "取消跳过",
    skipHint: "跳过后岛上不再提醒这个版本，以后的新版本照常提醒",
    skipped: (version) => `已跳过 v${version}，岛上不再提醒；仍可在这里手动安装`,
    autoTitle: "自动检查",
    autoCheck: "自动检查更新",
    autoCheckHint: "在应用运行时按所选频率检查；退出期间错过的检查会在下次启动后补查一次。",
    checkFrequency: "检查频率",
    checkFrequencyHint: "从上次成功检查起计算，修改后立即生效。",
    frequencyHours: (hours) => `每 ${hours} 小时`,
    reminderMode: "更新提醒方式",
    reminderHint: "发现新版本后如何提醒；同一版本的系统通知只发送一次。",
    reminderBadge: "仅岛上标记",
    reminderNotification: "岛上标记与系统通知",
    autoUpdate: "自动更新",
    autoUpdateHint: "发现新版本后在后台下载（按流量计费的网络不下载）。空闲时安装：锁屏或 10 分钟没有操作、没有 Agent 在运行或等你、前台没有全屏程序时安装并重启浮屿。",
    autoUpdateOff: "只提醒",
    autoUpdateDownload: "自动下载，手动安装",
    autoUpdateInstall: "自动下载，空闲时安装",
    readyHint: "安装时浮屿会重启一次",
    readyIdleHint: "空闲时自动安装，也可以现在就装；安装时浮屿会重启一次",
    downloadSource: (source) => `本次下载源：${source}`,
    installNow: "立即安装",
    nextCheck: (time) => `下次检查：${time}`,
    retryCheck: (time) => `下次重试：${time}`,
    schedulePaused: "下载或安装期间暂停自动检查",
    offline: "当前离线，联网后检查已到期的更新",
    pendingCheck: "已到检查时间，等待后台检查",
    notificationUnavailable: "系统通知不可用或被系统关闭，仍会显示岛上标记。",
    notificationTitle: "浮屿有新版本",
    notificationBody: (version) => `发现 v${version}，点击打开关于页面查看更新。`,
    lastChecked: (time) => `上次成功检查：${time}`,
    neverChecked: "还没有检查过",
    islandReminder: (version) => `发现新版本 v${version}，点击查看`,
    rollback: {
      rowTitle: "版本回退",
      rowHintPrevious: (version, time) => `上次从 v${version} 升级（${time}），可一键退回并按需恢复当时的备份。`,
      rowHintGeneric: "如果当前版本遇到问题，可退回到最近的稳定版或测试版。",
      quickAction: (version) => `一键回退到 v${version}`,
      otherVersions: "其他版本",
      hideVersions: "收起",
      pickVersion: "选择要回退的版本",
      pickAction: "回退",
      rollbackTo: (version) => `回退到 v${version}`,
      confirmTitle: (from, to) => `将浮屿从 v${from} 回退到 v${to}`,
      skipNotice: (version) => `回退后会自动跳过 v${version}，不再反复提醒更新，直到发布更新的版本。`,
      lostSettings: (version) => `v${version} 不认识你正在用的这些设置：`,
      lostSetting: {
        screenshotHistory: "截图历史「不保留」会变回保留 7 天，并重新开始保存截图。",
        titleOnly: "「只推标题」不起作用，发到聊天里的会话通知会带上回复内容。",
        presets: "样式预设只显示前 6 个，其余的可能会被删掉。",
        notFullscreen: "「不当全屏」名单不起作用，里面的程序铺满屏幕时，岛可能又会消失。",
        pluginEngine: "「AI 服务」里选的插件翻译引擎会变回 DeepSeek。",
        tuckChoices: "贴边隐藏里指定的软件，不管开关和时机，一到前台岛就收起。",
      },
      notFullscreenGone: "「不当全屏」名单会丢失，升回来也不会补回，要重新添加。里面的程序铺满屏幕时，岛可能又会消失。",
      lostSettingsComeBack: "之后再升回来，会自动补回这些设置。",
      restoreBackup: (time) => `同时恢复升级前的数据备份（${time}）`,
      restoreBackupHint: "会还原升级后改动过的设置、待办和本地数据；不勾选则保留当前数据，仅回退程序。",
      switchStable: "同时切换回稳定版通道",
      switchStableHint: "避免退回正式版后继续收到其他测试版推送。",
      startAction: "开始回退",
      rollbackAnywayAction: "不备份，仍然回退",
      devNotice: "这是开发版，不支持应用内回退。请在已安装的正式版或测试版中使用版本回退。",
      portableHint: (version) => `便携版不会自动覆盖程序：退出浮屿，下载 v${version} 便携压缩包并替换程序文件夹中的文件，data 文件夹不用动。`,
      portableDownload: (version) => `下载 v${version} 便携版`,
      downloading: (percent) => `正在下载回退版本 ${percent}%`,
      downloadingUnknown: "正在下载回退版本…",
      installing: "正在安装回退版本…",
      done: "回退完成，浮屿正在重启…",
      restartStalled: "回退已装好，但浮屿没有自动重启",
      restartStalledHint: "请手动重启浮屿，重启后回到所选版本",
      error: "版本回退失败",
      stableSuffix: "（正式版）",
    },
  },
};

export const en: SettingsProjectText = {
  title: "About the island",
  appName: "Fuyu",
  versionChip: (version) => `v${version}`,
  description: "Todos, clipboard, music, quick translation, AI status, and message alerts, gathered at the top of the screen.",
  updateSettingsTitle: "Update settings",
  linksTitle: "Links",
  helpTitle: "Help",
  systemTitle: "Reset and quit",
  hero: {
    stable: "Stable",
    beta: "Beta",
    devTag: "DEV build",
    devIsland: "Dev build · updates off",
    idle: "Not checked yet",
    checking: "Checking for updates…",
    latest: "Up to date",
    available: (version) => `v${version} available`,
    downloading: "Downloading update",
    ready: (version) => `v${version} downloaded`,
    installing: "Installing",
    done: "Updated, restart to finish",
    error: "Update check failed",
    installError: "Update install failed",
  },
  guide: "Welcome guide",
  guideHint: "The window shown on first start: language, island forms, appearance and modules, or replay the current What's New guide.",
  guideAction: "Open",
  whatsNewGuideAction: "What's New",
  tips: "Show tips on the island",
  tipsHint: "Now and then the collapsed island mentions something you may not know about: at most one a day, each only two or three times, and never again once you tick it. You can also turn them off from the bell on a tip.",
  usage: "Memory monitor",
  usageHint: "CPU and memory used by Fuyu's main program and plugin engine.",
  usageNow: (cpu, memory) => `Now: CPU ${cpu} · memory ${memory}`,
  usageAction: "Open",
  resetAll: "Reset all settings",
  resetAllHint: "Appearance, behaviour and every feature's settings go back to their defaults. Todos, notes, mailboxes, plugins, keys, style presets and the interface language are kept.",
  resetAllConfirm: "Reset",
  resetAllCancel: "Cancel",
  resetAllAction: "Reset",
  quit: "Quit the island",
  quitHint: "Same as Quit in the tray menu; start it again from the Start menu or a desktop shortcut.",
  quitHintMac: "Same as Quit in the menu bar icon's menu; open it again from the Applications folder or Launchpad.",
  quitAction: "Quit",
  website: "Website",
  websiteHint: "fuyu.tix.xin: features and downloads",
  releases: "Version history",
  releasesHint: "Every version's notes and downloads on the website",
  issues: "Feedback and community",
  issuesHint: "Report a problem or share ideas on the website's community page",
  star: "Enjoying your little island?",
  starHint: "Give it a Star on GitHub",
  latestRelease: "View latest release",
  latestReleaseHint: "See what washed ashore in the latest update",
  openFailed: "Couldn't open your browser. Please try again.",
  colophon: (version) => `Fuyu${version ? ` v${version}` : ""} · open source under AGPL-3.0 · built with Tauri and React`,
  diagnostics: {
    title: "Diagnostics", hint: "Preview and copy the app version, system and update status for a bug report.",
    preview: "Preview", copy: "Copy diagnostics", copied: "Copied", copyFailed: "Couldn't copy. Please try again.",
    loadFailed: "Couldn't read system information. Please try again.", close: "Hide",
    version: "App version", system: "Operating system", architecture: "Architecture", channel: "Update channel",
    autoCheck: "Automatic checks", interval: "Check frequency", lastCheck: "Last successful check", stage: "Update status",
    workbuddyCredits: "WorkBuddy credits left", enabled: "On", disabled: "Off",
  },
  community: {
    title: "Community",
    loading: "Loading the group list…",
    failed: "Couldn't load the group list. The network may be down.",
    retry: "Retry",
    openPage: "Open on the web",
    empty: "No groups yet.",
    openLink: "Open link",
    copyNumber: "Copy number",
    copied: "Copied",
    copyFailed: "Copy failed",
    number: (number) => `Group ${number}`,
    validUntil: (date) => `Valid through ${date}`,
    expired: "This QR code has expired. A new one is on the way; check back in a day or two.",
    imageFailed: "The QR code image could not be loaded. The network may be down.",
    scanHint: (app) => `Scan with ${app} to join`,
    qrAlt: (name) => `QR code for ${name}`,
    zoom: (name) => `Enlarge the QR code for ${name}`,
    zoomHint: "Click to enlarge",
    reloadImage: "Reload",
    savedAt: (time) => `Can't connect right now, so this is the last list we read. Last updated ${time}`,
    imageSavedAt: (time) => `QR code last updated ${time}`,
    viewerHint: (app) => `Scan with ${app} on your phone to join. No phone at hand? Copy the image and open it in ${app} on your computer`,
    copyImage: "Copy image",
    imageCopied: "Image copied",
    imageCopyFailed: "Couldn't copy the image",
    close: "Close",
    prev: "Previous group",
    next: "Next group",
    position: (index, total) => `${index} / ${total}`,
    platforms: { wechat: "WeChat", qq: "QQ", discord: "Discord", telegram: "Telegram", other: "Other" },
  },
  update: {
    title: "Check for updates",
    retry: "Try again",
    recheck: "Check again",
    versionLabel: (version) => `Version v${version}`,
    check: "Check",
    checking: "Checking for updates…",
    upToDate: "You're on the latest version",
    available: (version) => `Version v${version} is available`,
    download: "Download & install",
    portableDownload: "Download portable",
    portableHint: "The portable version doesn't update itself: quit Fuyu, then copy the files in the Fuyu folder of the new zip over the program folder. Leave the data folder as it is.",
    downloading: (percent) => `Downloading ${percent}%`,
    downloadingUnknown: "Downloading…",
    installing: "Installing…",
    done: "Update installed, restarting…",
    restartStalled: "Update installed, but the island didn't restart",
    restartStalledHint: "Restart the island to start using the new version",
    restartNow: "Restart now",
    error: "Try again later, or download it from the website.",
    errorDetail: (reason) => `Reason: ${reason}`,
    notesTitle: (version) => `What's new in v${version}`,
    notesShow: "Show",
    notesHide: "Hide",
    unavailable: "In-app updates aren't available here. Grab new versions from the release page.",
    manualOnly: "Manual updates only",
    storeUpdates: "Updated by Microsoft Store",
    storeUpdatesHint: "This is the Store version. Microsoft Store installs new versions for you.",
    channel: "Update channel",
    channelStable: "Stable",
    channelBeta: "Beta",
    channelStableHint: "Only final releases",
    channelBetaHint: "Try new features early, and still get final releases; may be less stable",
    openPage: "Check for updates",
    openPageHint: "Check for new versions and pick an update channel on the Updates page",
    skip: "Skip this version",
    unskip: "Don't skip",
    skipHint: "Skipping stops the island's reminder for this version; later versions still remind you",
    skipped: (version) => `v${version} is skipped, so the island won't remind you. You can still install it here`,
    autoTitle: "Automatic checks",
    autoCheck: "Check for updates automatically",
    autoCheckHint: "Check at the selected frequency while the app is running. A missed check runs once after the next launch.",
    checkFrequency: "Check frequency",
    checkFrequencyHint: "Counted from the last successful check. Changes take effect immediately.",
    frequencyHours: (hours) => `Every ${hours} hours`,
    reminderMode: "Update reminders",
    reminderHint: "Choose how new versions are announced. Each version gets at most one system notification.",
    reminderBadge: "Island markers only",
    reminderNotification: "Markers and system notifications",
    autoUpdate: "Automatic updates",
    autoUpdateHint: "New versions download in the background (not on a metered connection). Installing when idle: with the screen locked or 10 minutes without input, no agent running or waiting on you and no full-screen app in front, the island installs and restarts.",
    autoUpdateOff: "Remind only",
    autoUpdateDownload: "Download, install by hand",
    autoUpdateInstall: "Download, install when idle",
    readyHint: "The island restarts once to install",
    readyIdleHint: "Installs when the computer is idle, or install now; the island restarts once",
    downloadSource: (source) => `Downloaded from ${source}`,
    installNow: "Install now",
    nextCheck: (time) => `Next check: ${time}`,
    retryCheck: (time) => `Next retry: ${time}`,
    schedulePaused: "Automatic checks pause during download and installation",
    offline: "Offline. Overdue updates will be checked when the connection returns",
    pendingCheck: "Check due; waiting for the background check",
    notificationUnavailable: "System notifications are unavailable or disabled. Island markers still appear.",
    notificationTitle: "A new Fuyu version is available",
    notificationBody: (version) => `Version v${version} is available. Click to open About and see the update.`,
    lastChecked: (time) => `Last successful check: ${time}`,
    neverChecked: "Not checked yet",
    islandReminder: (version) => `Version v${version} is available. Click to see it`,
    rollback: {
      rowTitle: "Version rollback",
      rowHintPrevious: (version, time) => `Last updated from v${version} (${time}). Roll back in one click and optionally restore that backup.`,
      rowHintGeneric: "If this version causes trouble, roll back to a recent stable or beta build.",
      quickAction: (version) => `Roll back to v${version}`,
      otherVersions: "Other versions",
      hideVersions: "Hide",
      pickVersion: "Choose a version to roll back to",
      pickAction: "Roll back",
      rollbackTo: (version) => `Roll back to v${version}`,
      confirmTitle: (from, to) => `Roll Fuyu back from v${from} to v${to}`,
      skipNotice: (version) => `v${version} will be skipped automatically so you won't be nudged to install it again until a newer version comes out.`,
      lostSettings: (version) => `v${version} doesn't know these settings you use:`,
      lostSetting: {
        screenshotHistory: "“Don't keep” for screenshot history goes back to 7 days, and screenshots are saved to it again.",
        titleOnly: "“Titles only” has no effect, so session notices sent to chats include the reply again.",
        presets: "Only the first 6 style presets are shown. The others may be deleted.",
        notFullscreen: "The “Not full screen” list has no effect, so the island may disappear again when those programs fill the screen.",
        pluginEngine: "The plugin translation engine chosen under “AI services” goes back to DeepSeek.",
        tuckChoices: "The apps chosen for tucking tuck the island whenever they are in front, whatever their switch and timing say.",
      },
      notFullscreenGone: "The “Not full screen” list will be lost. Updating again does not bring it back, so you will have to add the programs again. The island may disappear when they fill the screen.",
      lostSettingsComeBack: "These settings are put back automatically when you update again.",
      restoreBackup: (time) => `Also restore the pre-update data backup (${time})`,
      restoreBackupHint: "Reverts settings, todos and local data changed since the update. Uncheck to keep your current data and only roll back the app.",
      switchStable: "Also switch back to the Stable channel",
      switchStableHint: "Stops beta builds from being offered again after rolling back to a final release.",
      startAction: "Start rollback",
      rollbackAnywayAction: "Roll back without backup",
      devNotice: "This is a development build and can't roll back in place. Use version rollback in an installed release or beta build.",
      portableHint: (version) => `The portable version doesn't replace itself: quit Fuyu, download the v${version} portable zip and copy over the program folder. Leave the data folder as it is.`,
      portableDownload: (version) => `Download v${version} portable`,
      downloading: (percent) => `Downloading rollback ${percent}%`,
      downloadingUnknown: "Downloading rollback…",
      installing: "Installing rollback…",
      done: "Rollback installed, restarting…",
      restartStalled: "Rollback installed, but the island didn't restart",
      restartStalledHint: "Restart the island to finish rolling back",
      error: "Version rollback failed",
      stableSuffix: " (Release)",
    },
  },
};
