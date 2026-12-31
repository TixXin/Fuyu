#[cfg_attr(windows, path = "words/win.rs")]
#[cfg_attr(target_os = "macos", path = "words/mac.rs")]
mod os;

use app_shell_core::settings::Language;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Zh,
    En,
}

impl Lang {
    pub fn chosen(language: Language) -> Self {
        match language {
            Language::System => Self::of_this_computer(),
            Language::Chinese => Self::Zh,
            Language::English => Self::En,
        }
    }

    pub fn of_this_computer() -> Self {
        if os::speaks_chinese() { Self::Zh } else { Self::En }
    }

    pub fn kit(self) -> app_kit::Lang {
        match self {
            Self::Zh => app_kit::Lang::Zh,
            Self::En => app_kit::Lang::En,
        }
    }

    pub fn locale(self) -> &'static str {
        match self {
            Self::Zh => "zh-CN",
            Self::En => "en",
        }
    }
}

macro_rules! words {
    ($($name:ident: $zh:literal, $en:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Word { $($name),* }

        impl Word {
            pub const fn text(self, lang: Lang) -> &'static str {
                match (self, lang) {
                    $((Self::$name, Lang::Zh) => $zh, (Self::$name, Lang::En) => $en,)*
                }
            }
        }
    };
}

words! {
    Name: "浮屿", "Fuyu";
    DevHint: "Fuyu 开发版", "Fuyu Dev";
    KeepsCrashing: "浮屿连着崩了好几次，先不自动打开了。\n\n要用安全模式再打开一次吗？", "Fuyu crashed several times in a row, so it stopped reopening itself.\n\nOpen it once more in safe mode?";
    Stuck: "浮屿已经开着，但没有回应。它可能是用管理员身份打开的，也可能正在退出，等一会儿再试。", "Fuyu is already open but does not answer. It may be running as administrator, or it may be closing. Try again in a moment.";
    HomeBusy: "数据目录可能正被另一台电脑使用。请先在那台电脑上退出浮屿。如果已经关机，请等 3 分钟再试。", "Another computer may be using this data folder. Quit Fuyu there first. If that computer is off, try again in 3 minutes.";
    CannotLock: "无法锁定数据目录，浮屿暂时打不开。", "Fuyu cannot open because it could not lock the data folder.";
    OldUnknown: "无法确认旧版浮屿是否已退出。为避免两个版本同时运行，新版暂时不会打开。", "Fuyu could not check that the old version has quit. The new version will stay closed to avoid running both at once.";
    OldStillOpen: "另一个浮屿还开着，多半是旧版。快捷键和 AI 钩子现在由它管，两个一起开会互相抢。\n\n要等它退出后，自动打开这一个吗？退出它：点它的菜单栏图标或托盘图标，选「退出」。", "Another Fuyu is still open, most likely the old version. It looks after the shortcuts and the AI hooks, and two at once would get in each other's way.\n\nWait for it to quit and then open this one by itself? To quit it, use its menu bar or tray icon.";
    WaitingHint: "Fuyu：等旧版退出", "Fuyu: waiting for the old version to quit";
    WaitingRow: "旧版浮屿还开着，等它退出", "The old Fuyu is open, waiting for it to quit";
    WaitingQuit: "不等了，退出", "Stop waiting and quit";
    StillWaiting: "旧版浮屿还开着。它一退出，新版就会自己打开。\n\n退出旧版：点它的菜单栏图标或托盘图标，选「退出」。", "The old Fuyu is still open. The new one opens by itself as soon as the old one quits.\n\nTo quit the old one, use its menu bar or tray icon.";
    NewInUse: "正在用新版。要用旧版，先退出新版", "You are using the new Fuyu. To use the old one, quit this one first";
    NoFolder: "找不到放数据的文件夹，浮屿打不开。", "Fuyu cannot open because there is no folder for its data.";
    Reopened: "浮屿刚才崩了，已经重新打开", "Fuyu crashed and has reopened";
    SafeOfficial: "安全模式：只开着官方插件", "Safe mode: only official plugins run";
    SafeCrashed: "浮屿刚才连着崩了几次，所以这样打开。", "Fuyu opened this way because it crashed several times in a row.";
    OpenNormally: "正常打开", "Open normally";
    WhatHappened: "看看怎么回事", "See what is wrong";
    Later: "5 分钟后再提醒", "Remind me in 5 minutes";
    ChooseHandler: "用哪个命令打开？关闭即可取消", "Open with which command? Close to cancel";
    Reminder: "提醒", "Reminder";
    OneReminder: "有一条新提醒", "1 new reminder";
    MoreWait: "还有 {} 条未处理的提醒", "{} more reminders are waiting";
    Install: "安装「{}」？", "Install “{}”?";
    Replace: "替换已装的「{}」？", "Replace “{}”?";
    RustPlugin: "Rust 插件", "Rust plugin";
    NodePlugin: "Node 插件", "Node plugin";
    NodeReady: "可复用已有的 Node", "Can reuse Node";
    NodePreparing: "正在准备 Node", "Preparing Node";
    NodeMissing: "还没准备 Node，确认后按需下载", "Node missing. Install may download it.";
    NodeUnknown: "不确定 Node 能否使用，可能装不上", "Node status unknown. Setup may fail.";
    NodeNoMarket: "市场未启动，无法准备 Node", "Market unavailable. No Node setup.";
    NodeSafe: "安全模式不准备 Node，装后停用", "Safe mode skips Node setup and activation.";
    InstallSafe: "安全模式下装后停用", "Safe mode keeps the plugin off.";
    OfficialSafe: "安全模式下无法核实官方来源。请正常打开浮屿再试。", "Safe mode cannot verify official files. Reopen Fuyu normally.";
    OfficialNoMarket: "市场未启动，无法核实官方来源。", "The market is unavailable. Fuyu cannot verify official files.";
    InstallUnavailable: "插件系统还没就绪。稍后再打开这个文件。", "Plugins are not ready. Reopen the file later.";
    Checked: "官方文件", "Official file";
    Older: "你装着的比它新。", "The one you have is newer.";
    TakenBack: "这一版已经被官方撤下。", "This version was withdrawn.";
    NotLookedUp: "先联网再装：太久没查它有没有被撤下了。联网后等一分钟，再打开一次。", "Go online before you install it: Fuyu has not checked for a while whether it was withdrawn. Wait a minute once you are online and open it again.";
    Unchecked: "本地文件未审核，请确认来源可信", "Unreviewed local file. Check the source.";
    InstallIt: "装上", "Install";
    NotNow: "不装", "Not now";
    Installed: "「{}」装好了", "“{}” is installed";
    InstalledOff: "安全模式下已停用。要单独排查，可在设置里手动启用。", "Disabled in safe mode. You can turn it on in Settings to test it separately.";
    NotInstalled: "「{}」没装上", "“{}” was not installed";
    DeveloperOff: "有插件想加载进来", "A plugin wants to load";
    DeveloperOffHelp: "先在设置的「开发者」页打开开发者模式。", "Turn on developer mode in Settings, Developer first.";
    DeveloperClash: "「{}」已经装过了", "“{}” is already installed";
    DeveloperClashHelp: "要换成开发中的这一份，去设置的「开发者」页。", "To replace it with the one in development, open Settings, Developer.";
    NotAPlugin: "这个文件装不了", "This file cannot be installed";
    Restored: "数据已经换回备份那时的样子", "Your data is back as it was in the backup";
    NotRestored: "备份没有恢复，现在的数据没动", "The backup was not restored. Your data is as it was";
    OldChanged: "旧版数据有变化，两份都已保留", "Old data changed. Both copies are kept.";
    OldUnchecked: "没能核对旧版数据", "Could not check the old data";
    OldRestoring: "旧版还有恢复任务，已保留原进度", "An old restore is pending. Its progress is safe.";
    BackingUp: "浮屿正在备份数据，马上就好", "Fuyu is backing up your data. It opens in a moment.";
    CheckForUpdate: "检查更新", "Check for updates";
    Checking: "正在检查更新", "Checking for updates";
    Downloading: "正在下载 {}", "Downloading {}";
    Installing: "正在安装 {}", "Installing {}";
    UpdateTo: "更新到 {} 并重开", "Update to {} and reopen";
    GetPortable: "下载便携版 {}", "Download portable {}";
    UpdateReady: "新版本 {} 下好了", "Version {} is ready";
    UpdateReadyHow: "装上要关掉再打开一次。也可以以后从托盘菜单装。", "Fuyu closes and opens again. You can also do it later from the tray menu.";
    UpdateDetails: "查看详情", "Details";
    UpdateNow: "现在更新", "Update now";
    UpdateFound: "有新版本 {}", "Version {} is out";
    UpdateByHand: "便携版不自己装。下载后盖到程序文件夹里。", "A portable copy does not install it. Download it and copy it over this folder.";
    OpenDownload: "去下载", "Download";
    UpdatePeekReady: "浮屿可更新", "Update ready";
    UpdatePeekPortable: "发现新版本", "New version";
    UpdatePeekDownloading: "正在下载更新", "Downloading update";
    UpdatePeekDownloadingBody: "浮屿 {} · 后台下载中", "Fuyu {} · in background";
    UpdatePeekFailed: "上次更新未完成", "Update rolled back";
    UpdatePeekFailedBody: "已恢复原版本，点击查看原因", "Restored previous version";
    UpdatePeekRolledBack: "已回退", "Restored";
    UpdatePeekNotes: "看更新", "Notes";
    UpdatePeekRestart: "重启更新", "Restart";
    UpdatePeekReason: "查看原因", "Details";
    NotUpdated: "没能更新到 {}", "The update to {} failed";
    StillTheOld: "还是原来的版本。可以从托盘菜单再试。", "You still have the old version. You can try again from the tray menu.";
    DataPutBack: "数据换回了升级前的备份。新版改过的那份另存在 {}", "Your data is back to how it was before the update. What the new version changed is saved in {}";
    NoRoomToBackUp: "升级前的备份没做成，数据没有动。请腾出约 {} MB 再从托盘菜单升级。", "The backup before the update could not be made, so your data was not touched. Free about {} MB and update again from the tray menu.";
    NoBackupFirst: "升级前的备份没做成，数据没有动。可以从托盘菜单再试。", "The backup before the update could not be made, so your data was not touched. You can try again from the tray menu.";
    NotOpenedNoRoom: "新版打开前要先备份数据，磁盘空间不够，所以没有打开，数据没有动。请腾出约 {} MB 再打开浮屿。", "This new version backs up your data before it opens. There was not enough room on the disk, so it did not open and your data was not touched. Free about {} MB and open Fuyu again.";
    NotOpenedNoBackup: "新版打开前要先备份数据，这次没做成，所以没有打开，数据没有动。请看看磁盘空间够不够，再打开浮屿。", "This new version backs up your data before it opens. That did not work, so it did not open and your data was not touched. Check that there is room on the disk, then open Fuyu again.";
    DataNotPutBack: "没能恢复升级前的备份。请检查备份是否完整、磁盘空间是否够用。", "The backup from before the update could not be restored. Check that the backup is complete and there is enough disk space.";
    UpToDate: "已经是最新版", "Fuyu is up to date";
    NotChecked: "这次没查到更新", "Updates could not be checked";
    NotStarted: "没能开始更新", "The update could not start";
    NotBackedUp: "换新版前的备份没做成", "Your data was not backed up for the new version";
    BackupIsDamaged: "那份备份坏了，或者不完整。", "That backup is damaged or incomplete.";
    DiskIsFull: "磁盘空间不够。", "There is not enough room on the disk.";
    GoBack: "要把数据换回 {}（{} 版）那时的样子吗？\n\n浮屿会关掉再打开，那以后改过的都会换掉。换之前先把现在的数据备份一份，想回来随时可以换回来。", "Go back to your data as it was on {} (version {})?\n\nFuyu will close and open again, and changes made since then are replaced. What you have now is backed up first, so you can return to it.";
    HalfRestored: "上次恢复备份停在了一半，有文件换不动，浮屿先不打开。\n\n关掉正在用这些文件的程序，再打开浮屿，它会接着做完。", "Restoring the backup stopped halfway because some files could not be moved, so Fuyu stays closed.\n\nClose the programs that use these files and open Fuyu again. It will finish the job.";
    Moved: "数据文件夹已经换到新位置", "Your data is in its new folder";
    NotMoved: "数据文件夹没换成，还在原来的位置", "Your data was not moved. It is where it was";
    FolderInUse: "新文件夹正被另一个浮屿用着。", "Another Fuyu is using the new folder.";
    FolderWillNotDo: "新文件夹现在不能用了，请重新选一个。", "The new folder cannot be used any more. Choose another one.";
    OnTheNetwork: "它在网络位置上。网络一断数据就读不到，也可能写坏，请选这台电脑上的文件夹。", "It is on the network. Your data could not be read, and could be damaged, when the network drops. Choose a folder on this computer.";
    FolderIsGone: "找不到数据文件夹。它所在的磁盘可能没插上，或者文件夹被移走了。\n\n接好磁盘再重试。浮屿不会另建一份空的数据。", "Your data folder cannot be found. Its disk may be unplugged, or the folder was moved.\n\nConnect the disk and try again. Fuyu will not start with empty data instead.";
    NoteIsBroken: "记着数据文件夹在哪的文件读不出来，浮屿先不打开，免得用错数据。\n\n过一会儿再重试。", "The file that says where your data folder is cannot be read, so Fuyu stays closed rather than use the wrong data.\n\nTry again in a moment.";
    OpenByHand: "数据已经搬到新文件夹。请再打开一次浮屿。", "Your data is in its new folder. Please open Fuyu again.";
    SeeLog: "原因写在日志里。", "The reason is in the log.";
    Damaged: "它不是插件，或者坏了。", "It is not a plugin, or it is damaged.";
    TooLarge: "它太大了。", "It is too large.";
    OfficialName: "它用了官方插件的名字，但认不出是官方出的。", "It uses the name of an official plugin but is not known to be one.";
    HasProgram: "里面夹着可以直接运行的程序。", "There is a program inside it.";
    Unreadable: "文件打不开。", "The file cannot be opened.";
    LinkNotOpened: "这个链接打不开", "This link cannot be opened";
    FileNotOpened: "这个文件打不开", "This file cannot be opened";
    TooManyAtOnce: "一次打开得太多了。", "Too many were opened at once.";
    ManyNotOpened: "有 {} 个打不开", "{} items cannot be opened";
    ManyInLog: "每一个的原因写在日志里。", "The log says why for each one.";
    NoHandler: "没有启用的插件能处理它。", "No enabled plugin handles it.";
    HandlerFailed: "原插件可能已更换或未响应。请检查后再试。", "The original plugin may have changed or stopped responding. Check it before trying again.";
    BadLink: "链接格式不对。", "The link is not valid.";
    FileTooLarge: "文件超过 64 KB。", "The file is larger than 64 KB.";
    FileNotUtf8: "文件不是 UTF-8 文本。", "The file is not UTF-8 text.";
    NotAFile: "只能打开单个文件，不能打开文件夹。", "Only a single file can be opened, not a folder.";
    FileUnreadable: "文件读不出来。", "The file could not be read.";
    SafeNothing: "安全模式：插件都停着", "Safe mode: plugins are off";
}
