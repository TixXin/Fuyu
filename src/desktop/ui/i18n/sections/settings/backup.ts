export type SettingsBackupText = {
  title: string;
  save: string;
  restore: string;
  saveAction: string;
  restoreAction: string;
  hint: string;
  hintMac: string;
  saved: (path: string) => string;
  reveal: string;
  revealMac: string;
  confirmRestore: string;
  confirmRestoreAction: string;
  restored: (count: number) => string;
  restart: string;
  problems: { notJson: string; notBackup: string; newerVersion: string; empty: string };
  updates: {
    title: string;
    hint: string;
    none: string;
    item: (from: string, to: string) => string;
    meta: (time: string, size: string, files: number) => string;
    restoreAction: string;
    beforeSync: (from: string) => string;
    confirmRestore: (from: string, time: string) => string;
    confirmRestoreBeforeSync: (time: string) => string;
    restoring: string;
    pending: string;
    broken: string;
    brokenFiles: (files: string) => string;
    installAnyway: string;
    installAnywayHint: string;
    installAnywayAction: string;
  };
  profile: {
    exportAction: string;
    exportHint: string;
    importAction: string;
    importHint: string;
    pickTitle: string;
    title: string;
    from: (source: string) => string;
    madeOn: (app: string, platform: string) => string;
    platforms: Record<string, string>;
    nothing: string;
    install: (count: number) => string;
    manual: (count: number) => string;
    manualHint: string;
    newerMajor: string;
    switches: (count: number) => string;
    on: string;
    off: string;
    pluginConfigs: (count: number) => string;
    builtins: (count: number) => string;
    settings: (keys: number, fields: number) => string;
    shortcuts: (count: number) => string;
    skippedShortcuts: (count: number) => string;
    skippedStorage: (count: number) => string;
    unsigned: string;
    signatureUnchecked: string;
    keeps: string;
    apply: string;
    applying: (done: number, total: number) => string;
    cancel: string;
    close: string;
    done: string;
    review: (names: string) => string;
    openMarket: string;
    unavailable: (names: string) => string;
    addresses: string;
    addressesHint: string;
    emptyAddress: string;
    moveAddress: (name: string) => string;
    moveSecure: (name: string) => string;
    addressesKept: (names: string) => string;
    setAgain: string;
    setAgainHint: string;
    failed: (detail: string) => string;
  };
};

export const zhCN: SettingsBackupText = {
  title: "备份与恢复",
  save: "备份",
  restore: "恢复",
  saveAction: "只备份设置",
  restoreAction: "选设置文件…",
  hint: "只备份设置：把外观、展开收起、快捷键、翻译、消息、AI Agent（提醒、审批、手机推送、声音）、歌词偏移、插件页面、更新等设置导出成一个文件，重装系统或换电脑后再导入。不包含待办、窗口位置和保存在 Windows 凭据管理器里的密钥与授权码。",
  hintMac: "只备份设置：把外观、展开收起、快捷键、翻译、消息、AI Agent（提醒、审批、手机推送、声音）、歌词偏移、插件页面、更新等设置导出成一个文件，重装系统或换电脑后再导入。不包含待办、窗口位置和保存在钥匙串里的密钥与授权码。",
  saved: (path) => `已导出到 ${path}`,
  reveal: "在文件夹中显示",
  revealMac: "在访达中显示",
  confirmRestore: "用这个文件里的设置替换当前设置？当前设置不会另外保存，需要的话请先导出一份。",
  confirmRestoreAction: "确认恢复",
  restored: (count) => `已恢复 ${count} 项设置。大部分立即生效，个别设置重启浮屿后生效。`,
  restart: "立即重启浮屿",
  problems: {
    notJson: "这个文件不是有效的 JSON，无法恢复。",
    notBackup: "这不是浮屿导出的设置文件。",
    newerVersion: "这个设置文件来自更新的版本，请先把浮屿更新到最新版。",
    empty: "这个文件里没有可以恢复的设置。",
  },
  updates: {
    title: "升级前的备份",
    hint: "每次安装更新前，浮屿自动把设置、待办、剪贴板记录、插件数据等备份到数据文件夹的 backups，核对无误才安装，只留最近 3 份。不含截图、缓存和凭据里的密码。恢复会把数据换回备份时的样子并重启浮屿，不会改回旧版本的程序。",
    none: "还没有备份。下次安装更新前会自动备份。",
    item: (from, to) => `${from} → ${to}`,
    meta: (time, size, files) => `${time} · ${size} · ${files} 个文件`,
    restoreAction: "恢复…",
    beforeSync: (from) => `${from} · 第一次同步前`,
    confirmRestore: (from, time) => `把数据恢复到 ${time}（${from} 升级前）的样子？之后对设置、待办、剪贴板记录、插件数据等的改动会丢失，浮屿会立即重启。`,
    confirmRestoreBeforeSync: (time) => `把数据恢复到 ${time}（第一次同步前）的样子？之后对设置、待办、剪贴板记录、插件数据等的改动会丢失，浮屿会立即重启。`,
    restoring: "正在恢复…",
    pending: "已恢复设置，重启浮屿后放回其余数据。",
    broken: "升级后有数据没读出来，可以从升级前的备份恢复。",
    brokenFiles: (files) => `读不出来的文件已另存为：${files}`,
    installAnyway: "不备份，仍然安装",
    installAnywayHint: "备份失败时才显示。出问题就没法从备份恢复。",
    installAnywayAction: "仍然安装",
  },
  profile: {
    exportAction: "设置和插件一起备份",
    exportHint: "设置和插件一起备份：存成配置包（.fuyu-profile），记下装了哪些插件和它们的设置、内置功能的开关、岛的布局和各项设置，新电脑上一次导入就配齐。本机路径、命令、屏幕、邮箱账号和所有密钥都不带。也可以用命令行 fuyu profile export / apply。",
    importAction: "选配置包…",
    importHint: "设置文件会直接替换现在的设置。配置包先列出要装的插件和要改的设置，确认后才动。包里没有的插件和设置不会删除。",
    pickTitle: "选择浮屿配置包",
    title: "导入配置包",
    from: (source) => `来自 ${source}`,
    madeOn: (app, platform) => `由 ${platform} 上的浮屿 ${app} 导出`,
    platforms: { windows: "Windows", macos: "Mac", linux: "Linux" },
    nothing: "和本机一样，没有要装或要改的。",
    install: (count) => `安装 ${count} 个插件`,
    manual: (count) => `${count} 个插件要自己装`,
    manualHint: "这些是从文件装的插件，市场里没有，要找原来的安装包。",
    newerMajor: "市场里是更新的大版本",
    switches: (count) => `${count} 个插件改开关`,
    on: "打开",
    off: "关闭",
    pluginConfigs: (count) => `${count} 个插件按包里的设置改`,
    builtins: (count) => `${count} 个内置功能改开关或设置`,
    settings: (keys, fields) => `改 ${fields} 项设置（${keys} 组）`,
    shortcuts: (count) => `改 ${count} 个插件快捷键`,
    skippedShortcuts: (count) => `跳过 ${count} 个快捷键：配置包来自另一个系统，按键对不上。`,
    skippedStorage: (count) => `跳过 ${count} 个插件的数据快照，这个版本还不能导入。`,
    unsigned: "这个配置包没有签名，请确认来源可信。",
    signatureUnchecked: "这个配置包带了签名，但这个版本还不能核对，按未签名处理。",
    keeps: "这台电脑的屏幕、路径、账号相关的设置保持不变。",
    apply: "应用",
    applying: (done, total) => `正在应用（${done}/${total}）…`,
    cancel: "取消",
    close: "关闭",
    done: "已应用。大部分立即生效，个别设置重启浮屿后生效。",
    review: (names) => `这些插件要在市场页逐个确认后再装：${names}`,
    openMarket: "打开插件市场",
    unavailable: (names) => `市场里没有，没装上：${names}`,
    addresses: "插件会连的服务器地址",
    addressesHint: "这些地址来自配置包，插件会往那里发请求，请看一眼是不是你的。",
    emptyAddress: "（空）",
    moveAddress: (name) => `「${name}」在这台电脑上存着密钥，先保留本机的地址。勾上才换成配置包里的，之后密钥会发往新地址。`,
    moveSecure: (name) => `「${name}」在这台电脑上存着密钥，先保留本机的地址和加密设置。勾上才换成配置包里的，之后密钥可能不加密就发出去，或不再核对服务器的身份。`,
    addressesKept: (names) => `这些插件存着密钥，保留了本机的服务器地址或加密设置：${names}`,
    setAgain: "这些要在这台电脑上重新设置",
    setAgainHint: "路径、命令和程序位置只对原来那台电脑有效，配置包里没带；存着密钥的列表和配置包里的对不上时，也保留本机的。请到插件的设置里填或改。",
    failed: (detail) => `有些没应用成功：${detail}`,
  },
};

export const en: SettingsBackupText = {
  title: "Backup and restore",
  save: "Back up",
  restore: "Restore",
  saveAction: "Settings only",
  restoreAction: "Settings file…",
  hint: "Settings only: export appearance, expand and tuck, shortcuts, translation, messages, AI Agent (alerts, approvals, phone push, sounds), lyrics offsets, plugin pages, updates and other settings to a file, and import it after reinstalling or on another computer. Todos, window positions, and keys and codes kept in Windows Credential Manager are not included.",
  hintMac: "Settings only: export appearance, expand and tuck, shortcuts, translation, messages, AI Agent (alerts, approvals, phone push, sounds), lyrics offsets, plugin pages, updates and other settings to a file, and import it after reinstalling or on another computer. Todos, window positions, and keys and codes kept in the keychain are not included.",
  saved: (path) => `Exported to ${path}`,
  reveal: "Show in folder",
  revealMac: "Show in Finder",
  confirmRestore: "Replace the current settings with the ones in this file? The current settings are not saved separately; export them first if you need them.",
  confirmRestoreAction: "Confirm restore",
  restored: (count) => `Restored ${count} settings. Most apply now; a few apply after the island restarts.`,
  restart: "Restart the island",
  problems: {
    notJson: "This file is not valid JSON and cannot be restored.",
    notBackup: "This is not a settings file exported by Fuyu.",
    newerVersion: "This settings file comes from a newer version. Update the island first.",
    empty: "This file has no settings to restore.",
  },
  updates: {
    title: "Backups before updates",
    hint: "Before each update is installed, the island backs up your settings, todos, clipboard history, plugin data and more to the backups folder in its data folder, checks the copy, and only then installs. The latest 3 are kept. Screenshots, caches and passwords in your credentials are not included. Restoring puts your data back as it was and restarts the island; it doesn't bring back the old version of the app.",
    none: "No backups yet. One is made automatically before the next update is installed.",
    item: (from, to) => `${from} → ${to}`,
    meta: (time, size, files) => `${time} · ${size} · ${files} files`,
    restoreAction: "Restore…",
    beforeSync: (from) => `${from} · before the first sync`,
    confirmRestore: (from, time) => `Put your data back as it was at ${time} (before updating from ${from})? Changes made since then to settings, todos, clipboard history, plugin data and more will be lost, and the island restarts right away.`,
    confirmRestoreBeforeSync: (time) => `Put your data back as it was at ${time} (before the first sync)? Changes made since then to settings, todos, clipboard history, plugin data and more will be lost, and the island restarts right away.`,
    restoring: "Restoring…",
    pending: "Settings restored; the rest of the data goes back when the island restarts.",
    broken: "Some data could not be read after the update. You can restore a backup made before it.",
    brokenFiles: (files) => `The unreadable files were set aside as: ${files}`,
    installAnyway: "Install without a backup",
    installAnywayHint: "Shown only when the backup failed. If something goes wrong, there is no backup to restore.",
    installAnywayAction: "Install anyway",
  },
  profile: {
    exportAction: "Settings and plugins",
    exportHint: "Settings and plugins: a profile (.fuyu-profile) records your plugins and their settings, which built-in features are on, the island layout and your settings, so a new computer is set up in one import. Paths, commands, screens, mail accounts and all keys stay behind. The command line works too: fuyu profile export / apply.",
    importAction: "Profile…",
    importHint: "A settings file replaces your current settings right away. A profile lists the plugins to install and the settings to change first, and changes nothing until you confirm. Plugins and settings missing from the profile are not removed.",
    pickTitle: "Choose a Fuyu profile",
    title: "Import profile",
    from: (source) => `From ${source}`,
    madeOn: (app, platform) => `Exported by Fuyu ${app} on ${platform}`,
    platforms: { windows: "Windows", macos: "Mac", linux: "Linux" },
    nothing: "Same as this computer: nothing to install or change.",
    install: (count) => `Install ${count} plugin${count === 1 ? "" : "s"}`,
    manual: (count) => `${count} plugin${count === 1 ? "" : "s"} to install yourself`,
    manualHint: "These were installed from files and are not in the market; find the original packages.",
    newerMajor: "newer major version in the market",
    switches: (count) => `Turn ${count} plugin${count === 1 ? "" : "s"} on or off`,
    on: "on",
    off: "off",
    pluginConfigs: (count) => `Set ${count} plugin${count === 1 ? "" : "s"} up as in the profile`,
    builtins: (count) => `Change ${count} built-in feature${count === 1 ? "" : "s"}`,
    settings: (keys, fields) => `Change ${fields} setting${fields === 1 ? "" : "s"} (${keys} group${keys === 1 ? "" : "s"})`,
    shortcuts: (count) => `Change ${count} plugin shortcut${count === 1 ? "" : "s"}`,
    skippedShortcuts: (count) => `Skipping ${count} shortcut${count === 1 ? "" : "s"}: the profile comes from another system, so the keys don't match.`,
    skippedStorage: (count) => `Skipping the data snapshot of ${count} plugin${count === 1 ? "" : "s"}; this version can't import it yet.`,
    unsigned: "This profile is not signed. Make sure you trust where it came from.",
    signatureUnchecked: "This profile carries a signature, but this version can't check it yet, so it is treated as unsigned.",
    keeps: "Settings tied to this computer's screens, paths and accounts stay as they are.",
    apply: "Apply",
    applying: (done, total) => `Applying (${done}/${total})…`,
    cancel: "Cancel",
    close: "Close",
    done: "Applied. Most changes take effect now; a few after the island restarts.",
    review: (names) => `Confirm these in the plugin market one by one before installing: ${names}`,
    openMarket: "Open plugin market",
    unavailable: (names) => `Not in the market, not installed: ${names}`,
    addresses: "Servers the plugins will connect to",
    addressesHint: "These addresses come from the profile and the plugins will send requests there. Check that they are yours.",
    emptyAddress: "(empty)",
    moveAddress: (name) => `${name} has keys stored on this computer, so its address here is kept. Tick to use the one from the profile; the keys will then be sent there.`,
    moveSecure: (name) => `${name} has keys stored on this computer, so its address and encryption settings here are kept. Tick to use the ones from the profile; the keys may then be sent unencrypted or without checking who the server is.`,
    addressesKept: (names) => `These plugins have stored keys, so their server addresses or encryption settings on this computer were kept: ${names}`,
    setAgain: "Set these again on this computer",
    setAgainHint: "Paths, commands and program locations belong to one computer, so the profile leaves them out. A list that holds keys also stays as it is here when it does not match the profile. Fill in or change these in the plugin's settings.",
    failed: (detail) => `Some changes did not apply: ${detail}`,
  },
};
