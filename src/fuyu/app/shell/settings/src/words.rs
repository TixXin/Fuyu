use app_kit::Lang;
use gpui::SharedString;

macro_rules! words {
    ($($name:ident: $zh:literal, $en:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Word { $($name),* }

        impl Word {
            pub const ALL: &'static [Self] = &[$(Self::$name),*];

            pub const fn text(self, lang: Lang) -> &'static str {
                match (self, lang) {
                    $((Self::$name, Lang::Zh) => $zh, (Self::$name, Lang::En) => $en,)*
                }
            }

            pub fn shared(self, lang: Lang) -> SharedString {
                self.text(lang).into()
            }
        }
    };
}

words! {
    RustPlugin: "Rust 插件", "Rust plugin";
    NodePlugin: "Node 插件", "Node plugin";
    NodeUnavailable: "要先下载 Node 才能运行这个插件", "Download Node to run this plugin";
    PluginSettings: "插件设置", "Plugin settings";
    PluginNames: "哪个插件", "Which plugin";
    Nothing: "没有可改的设置", "Nothing to set up";
    NothingHint: "开着的插件有设置时，会出现在这里", "Settings of the plugins you turn on show up here";
    Later: "这个版本还不能在这里改", "This version cannot change it here yet";
    NotSaved: "没有存上", "Not saved";
    Approvals: "代答审批", "Answering approvals";
    DeputyAsk: "谁能替我点「允许」", "Who may press Allow for me";
    DeputyHelp: "AI 要审批时只认这一个插件代答，每次都留记录", "Only this plugin may answer AI approvals for you, and every answer is noted";
    Nobody: "没有人", "Nobody";
    DeputyStop: "一键关掉", "Stop in one press";
    DeputyOff: "关掉代答", "Turn off";
    DeputyLapsed: "「{}」不再替你点「允许」了", "{} no longer presses Allow for you";
    DeputyLapsedHelp: "它换成了别处来的版本。还想让它代答，就在上面重新选它", "It was replaced by a version from another source. To let it answer again, choose it above";
    DeputySeen: "知道了", "Got it";
    PhoneAsk: "允许「{}」点「允许」", "Let {} press Allow";
    PhoneSameName: "{name}（有重名，指纹 {print} 开头）", "{name} (same name twice, fingerprint starts with {print})";
    PhoneHelp: "指纹 {print}，{since} 起配对", "Fingerprint {print}, paired since {since}";
    PhonesHint: "手机上看到的命令由手机远控插件转过去。手机每次点「允许」都有记录，写明是哪台手机", "The command a phone shows is passed on by the phone remote plugin. Every Allow from a phone is noted, with the name of the phone";
    Settings: "设置", "Settings";
    TabHome: "首页", "Home";
    TabGeneral: "通用", "General";
    TabLook: "外观", "Appearance";
    TabBehavior: "行为", "Behavior";
    TabNotices: "通知", "Notifications";
    TabShortcuts: "快捷键", "Shortcuts";
    TabCorePlugins: "核心插件", "Core plugins";
    TabOtherPlugins: "第三方插件", "Community plugins";
    GroupMore: "更多", "More";
    MoreEmpty: "暂无选项", "No options yet";
    TabAbout: "关于", "About";
    PanelMenu: "菜单", "Menu";
    PanelSearch: "搜索", "Search";
    PanelChanged: "改过的设置", "Changed settings";
    NoPluginSettings: "这个插件没有可以调的设置", "This plugin has no settings";
    SearchPlugins: "搜索插件", "Search plugins";
    ShownName: "列出哪些", "What to list";
    ShownAll: "全部", "All";
    ShownOn: "已开启", "On";
    ShownSettings: "有设置", "With settings";
    SizeName: "窗口尺寸", "Window size";
    SizeSmall: "小", "Small";
    SizeUsual: "标准", "Standard";
    SizeLarge: "大", "Large";
    SizeHuge: "特大", "Extra large";
    SizeMine: "我存的", "Saved";
    SizeSave: "保存当前尺寸", "Save this size";
    SizeStay: "记住窗口位置", "Remember where the window is";
    SizeListed: "上面已经有了", "Already in the list";
    SizeDrop: "删掉存过的", "Delete a saved size";
    SizeTooBig: "这块屏幕放不下", "Does not fit on this screen";
    SizeFull: "全屏时不能改", "Not while in full screen";
    LookToLight: "换成浅色", "Switch to light";
    LookToDark: "换成深色", "Switch to dark";
    LookMore: "右键选深浅", "Right-click to pick a shade";
    LookName: "窗口底色", "Window color";
    GroundDark: "深色", "Dark";
    GroundSoftDark: "柔和深色", "Soft dark";
    GroundSoftLight: "柔和浅色", "Soft light";
    GroundLight: "浅色", "Light";
    StageName: "岛现在的样子", "How the island looks now";
    StageClosed: "收起", "Closed";
    StageOpen: "展开", "Open";
    StagePressToOpen: "点一下展开", "Click to open";
    StagePressToClose: "点一下收起", "Click to close";
    Whereabouts: "现在的位置", "Where you are";
    Search: "搜索设置", "Search settings";
    ClearSearch: "清空搜索", "Clear search";
    BackToSearch: "返回搜索结果", "Back to results";
    BackToList: "返回插件列表", "Back to plugins";
    BrowseMarket: "去插件市场", "Browse plugins";
    NoLongerInstalled: "这个插件没有安装，可以在市场查找", "This plugin is not installed. Look for it in the market.";
    NotVisible: "当前条件下没有这一项", "This setting is currently unavailable";
    NoHandlers: "还没有可选的处理者", "No handlers available yet";
    NoLayout: "还没有插件添加界面", "No plugin has added a view yet";
    LayoutTitle: "界面布局", "Plugin layout";
    ShopUnavailable: "市场还没准备好，已装插件仍可管理", "The market is not ready. You can still manage installed plugins.";
    PreviewFont: "设置字体", "Choose font";
    PreviewPulse: "设置亮点颜色", "Set pulse color";
    PreviewCorner: "设置面板圆角", "Set panel corners";
    PreviewDisplay: "选择显示器", "Choose display";
    LayoutHint: "选择位置，调整插件在哪里显示", "Choose a location to change where plugins appear";
    NoDeveloper: "还没有加载开发目录", "No development folder loaded";
    DeveloperHint: "这里可以查看本地插件和运行状态", "Local plugins and their runtime status will appear here";
    NoNotices: "还没有提醒来源", "No notification sources yet";
    NoticePause: "暂停岛上提醒", "Pause island alerts";
    NoticeResume: "恢复岛上提醒", "Resume island alerts";
    NoticePaused: "已暂停。关闭此开关即可恢复。", "Paused. Turn this off to resume.";
    NoticeStyle: "提醒方式", "Alert style";
    NoticeMode: "默认方式", "Default style";
    NoticeLine: "单行预览", "One-line preview";
    NoticeBanner: "横幅", "Banner";
    NoticePanel: "自动展开", "Auto-expand";
    NoticeDuration: "停留时间", "Stay open for";
    NoticeSeconds: " 秒", " s";
    NoticeSources: "按来源设置", "By source";
    NoticeEmpty: "启用提供岛上提醒的插件后，来源会出现在这里。", "Sources appear when you enable plugins that send island alerts.";
    NoticeDefault: "跟随默认", "Use default";
    NoticeOn: "开启", "On";
    NoticeOff: "关闭", "Off";
    NoticeUnchanged: "已经是这个值，无需保存", "Already set. No change needed.";
    NoticeUnread: "没能读到通知设置", "Could not read notification settings";
    NoticeInvalid: "通知设置格式有误，无法保存", "Invalid notification settings. Changes cannot be saved.";
    NoticeUnavailable: "暂时无法保存通知设置", "Notification settings are temporarily unavailable.";
    NoticeWanted: "你的选择是「{}」", "You chose {}.";
    NoticeKeep: "保留当前值", "Keep current";
    NoticeApply: "用我的选择", "Use mine";
    Prerequisite: "先查看", "See first";
    SearchNothing: "没有找到", "Nothing found";
    SearchHint: "换个词试试，中文英文都行", "Try another word, in Chinese or English";
    Pages: "设置的页", "Settings pages";
    Minimize: "最小化", "Minimize";
    Maximize: "最大化", "Maximize";
    Restore: "还原", "Restore";
    Close: "关闭", "Close";
    NotRead: "有几项设置这一版读不懂，先按默认值来", "This version does not understand some settings and uses their defaults";
    SetAside: "盖掉了这一版读不懂的设置，改之前的文件另存在", "Settings this version does not understand were replaced. The file from before is kept at";
    ChangedNothing: "都还是默认的", "Everything is at its default";
    ChangedHint: "改过的设置会自动列在这里", "Settings you change are listed here";
    ShortcutsNothing: "还没有可以设快捷键的命令", "No commands to give keys to yet";
    HeldBy: "这组键现在归：", "These keys belong to: ";
    KeysTaken: "被别的程序占着，换一组键", "Another program is using these keys. Pick others.";
    KeysNotAllowed: "系统不让用这组键，换一组", "The system does not allow these keys. Pick others.";
    PluginsNothing: "还没有装插件", "No plugins installed";
    PluginsHint: "装上的插件会列在这里", "Plugins you install are listed here";
    PluginOpen: "开着", "On";
    PluginDetails: "详情", "Details";
    PluginSettingsOpen: "它的设置", "Its settings";
    Trail: "流水", "What it touched";
    TrailNothing: "还没有碰过自己以外的东西", "It has not touched anything outside itself";
    Uninstall: "卸载，留着数据", "Uninstall, keep its data";
    UninstallAsk: "再点一次卸载", "Press again to uninstall";
    UninstallAll: "卸载，数据也删掉", "Uninstall and delete its data";
    UninstallAllAsk: "再点一次，数据和存着的密码都找不回来", "Press again; its data and saved passwords cannot be recovered";
    NotDone: "没有做成", "It did not work";
    Times: "次", "times";
    StateOff: "已停用", "Off";
    StatePaused: "已暂停", "Paused";
    StateFaults: "出错太多，停了", "Stopped after errors";
    StateRevoked: "已被撤下", "Withdrawn";
    StateNotNeeded: "没装它配合的软件", "Its program is not installed";
    StateIdle: "待命", "Ready";
    ServiceMissing: "没有这个版本。到插件市场查找提供它的插件", "Version missing. Find a provider in the market.";
    ServiceOff: "在插件列表中启用它", "Enable it in the plugin list";
    ServiceReady: "可用", "Ready";
    ServiceFailed: "启动失败。请查看提供方的插件详情", "Failed to start. Check the provider’s details.";
    StateStarting: "正在启动", "Starting";
    StateRunning: "在运行", "Running";
    StateWaiting: "在等别的插件", "Waiting for another plugin";
    StateUpdating: "正在换新版", "Updating";
    StateBroken: "坏了", "Not working";
    StateSlowed: "太忙，已放慢", "Busy, slowed down";
    DidOtherSecret: "读了别处的密码", "Read a password from elsewhere";
    DidLent: "把数据借给了别的插件", "Lent data to another plugin";
    DidNotifications: "读了别的程序的通知", "Read the notifications of other apps";
    DidClipboard: "读了剪贴板", "Read the clipboard";
    DidProgram: "运行了程序", "Ran a program";
    DidOutsideRead: "读了文件", "Read files";
    DidOutsideWrite: "写了文件", "Wrote files";
    DidOutsideDelete: "删了文件", "Deleted files";
    DidDomain: "连了网站", "Reached a site";
    DidApproval: "替你答了审批", "Answered an approval";
    OverviewPlugins: "开着的插件", "Plugins on";
    OverviewTroubled: "出了问题的插件", "Plugins in trouble";
    OverviewChanged: "改过的设置", "Settings changed";
    OverviewIsland: "岛的设置", "The island";
    BadProxyHost: "主机没填或者写得不对", "The host is missing or not valid";
    BadProxyPort: "端口要在 1 到 65535 之间", "The port must be from 1 to 65535";
    AtLogin: "登录时打开浮屿", "Open Fuyu when you sign in";
    AtLoginHelp: "也就是开机自启：登录这台电脑后，岛自动出现", "Launch at startup: the island appears after you sign in to this computer";
    AtLoginBlocked: "开机自启在任务管理器的「启动应用」里被关掉了，打开这个开关就恢复", "Launch at startup is turned off under Startup apps in Task Manager. Turn this on to bring it back";
    AtLoginBlockedMac: "macOS 不让浮屿在登录时打开。打开这个开关会带你去系统设置的「登录项」，在那里打开浮屿就行", "macOS does not let Fuyu open at login. Turn this on to go to Login Items in System Settings and allow Fuyu there";
    AtLoginElsewhere: "现在开机打开的是另一份浮屿，打开这个开关就换成这一份", "Another copy of Fuyu opens at startup now. Turn this on to use this copy instead";
    StartupDisplay: "启动与显示", "Startup and display";
    ShowFuyu: "显示浮屿", "Show Fuyu";
    ShowFuyuHelp: "关闭只隐藏岛，浮屿仍在运行。重新打开这个开关即可找回。", "Turn this off to hide the island. Fuyu keeps running. Turn it back on here.";
    ShowFuyuHelpMac: "关闭只隐藏岛，浮屿仍在运行。重新打开这个开关即可找回。", "Turn this off to hide the island. Fuyu keeps running. Turn it back on here.";
    FuyuHidden: "岛已隐藏，浮屿仍在运行。打开这个开关即可找回。", "The island is hidden. Fuyu is still running. Turn this on to show it.";
    AppLanguage: "界面语言", "App language";
    AppLanguageHelp: "切换语言可能会重启插件，中断当前任务。", "Changing the language may restart plugins and interrupt their work.";
    LoginFeedback: "登录启动", "Startup";
    LoginUnknown: "无法确认登录启动状态。可在系统中查看启动项。", "Startup status is unknown. Check your system's startup settings.";
    LoginBlocked: "Windows 已禁用此启动项。可在这里或任务管理器的「启动应用」中启用。", "Disabled in Windows. Turn it on here or in Task Manager's Startup apps.";
    LoginBlockedMac: "macOS 尚未批准。打开开关，前往「系统设置」的「登录项」允许浮屿启动。", "macOS approval is needed. Turn this on to open Login Items in System Settings.";
    LoginElsewhere: "启动项指向另一份浮屿。打开后改用这一份，无法在这里撤销。", "Startup points to another copy of Fuyu. Turn this on to use this copy. You can't undo that here.";
    LoginPending: "Windows 仍未允许启动。请检查任务管理器的「启动应用」。", "Still disabled. Check Startup apps in Task Manager.";
    LoginPendingMac: "等待批准。请在「系统设置」的「登录项」中允许浮屿启动。", "Approval needed. Allow Fuyu in Login Items in System Settings.";
    LoginChanged: "已改用这份浮屿。如需换回，请在另一份浮屿里开启登录启动。", "This copy will start at login. To switch back, enable startup in the other copy.";
    LoginAllowed: "已允许登录启动。可在系统中禁用此启动项。", "Startup is allowed. You can disable it in your system settings.";
    LoginFailed: "保存失败。请检查任务管理器的「启动应用」。", "Save failed. Check Startup apps in Task Manager.";
    LoginFailedMac: "保存失败。请检查「系统设置」的「登录项」。", "Save failed. Check Login Items in System Settings.";
    LoginPathLong: "启动命令过长。请改用较短的安装路径。", "Startup command too long. Use a shorter installation path.";
    LoginPathInvalid: "启动项无法使用当前路径。请检查安装位置。", "Invalid startup path. Check the installation location.";
    ReadFailed: "没能读到这项设置", "Could not read this setting";
    ReadUnconfirmed: "无法确认当前值。请在上方重新读取。", "Could not confirm the current value. Use Reload above.";
    ReadAgain: "重新读取", "Reload";
    SavingSetting: "正在保存…", "Saving...";
    ReadingSetting: "正在读取…", "Reading...";
    NotApplied: "保存失败，仍用原值。", "Not saved. The previous value is still in use.";
    SaveUnconfirmed: "保存失败，无法确认当前值。请重新读取。", "Save failed. Reload to check the current value.";
    SaveConflict: "保存失败。请先核对最新值再修改。", "Save failed. Check the current value before editing again.";
    SavedWithBackup: "已保存，旧设置已备份。", "Saved. Previous settings backed up.";
    ChangedOutside: "这项设置已在别处更改，已显示最新值", "Changed elsewhere. Showing the current value.";
    RetrySetting: "重试", "Retry";
    UndoSetting: "撤销", "Undo";
    UndoLastSave: "撤销上次保存", "Undo last save";
    UndoFailed: "撤销失败，仍用上次保存的值。", "Undo failed. The saved value is still in use.";
    UndoneSetting: "已撤销", "Change undone";
    SavedSetting: "已保存", "Saved";
    SafeMode: "安全模式", "Safe mode";
    SafeModeHelp: "只开官方插件，或者全都不开，看毛病还在不在", "Runs only official plugins, or none, to see whether the problem is still there";
    ModeUsual: "现在是正常打开的", "Fuyu opened normally";
    ModeOfficial: "现在是安全模式：只开着官方插件", "Safe mode is on: only official plugins run";
    ModeNothing: "现在是安全模式：插件都停着", "Safe mode is on: no plugins run";
    ModeCrashed: "因为浮屿刚才连着崩了几次", "Fuyu crashed several times in a row";
    ModeAsked: "因为这次是要求用安全模式打开的", "It was asked to open in safe mode";
    PluginsNotRunning: "插件没有跑起来，重新打开浮屿试试", "The plugins did not start. Try reopening Fuyu";
    ReopenUsual: "正常打开", "Open normally";
    ReopenSafe: "用安全模式重新打开", "Reopen in safe mode";
    ReopenAgain: "重新打开", "Reopen";
    FindPlugin: "找出是哪个插件", "Find the plugin that causes it";
    FindPluginHelp: "每次先停一半插件，问你毛病还在不在，几步就能找到", "Pauses half of the plugins at a time and asks whether the problem is still there. It takes a few steps";
    FindStart: "开始找", "Start";
    FindAgain: "再找一次", "Search again";
    FindStep: "第 {} 步：停了一部分插件，毛病还在吗？", "Step {}: some plugins are paused. Is the problem still there?";
    FindInSafe: "安全模式里看不出来，先正常打开再回答。要是一打开就崩，那就是还在", "Safe mode hides it, so open normally before you answer. If Fuyu crashes right away, the problem is still there";
    FindStill: "还在", "Still there";
    FindGone: "没了", "It is gone";
    FindStop: "不找了", "Stop searching";
    FindFound: "找到了，是「{}」，已经把它停用了", "Found it: {}. It has been turned off";
    FindNoPlugin: "插件都停了毛病还在，所以不是插件引起的。插件都恢复原样了", "The problem stays with every plugin paused, so no plugin causes it. The plugins are back as they were";
    FindNothingOn: "没有开着的插件，不用找", "No plugins are on, so there is nothing to search";
    FindOpen: "去看插件", "Go to the plugins";
    Diagnostics: "诊断信息", "Diagnostics";
    DiagnosticsHelp: "报告问题时附上它。复制的就是下面这些字，密码和用户名已经去掉", "Attach this when you report a problem. Exactly the text below is copied, without passwords or your user name";
    DiagnosticsTouched: "带上插件动过什么", "Include what plugins touched";
    DiagnosticsTouchedHelp: "会多出每个插件读写过的文件、连过的网站和运行过的程序", "Adds the files each plugin read or wrote, the sites it reached and the programs it ran";
    DiagnosticsReading: "正在整理", "Collecting";
    DiagnosticsCopy: "复制", "Copy";
    DiagnosticsCopied: "复制好了", "Copied";
    HookAsk: "的审批由谁接", "approvals are taken by";
    ShopNothing: "市场里还没有插件", "There are no plugins in the market yet";
    ShopNotRead: "还没有读到市场", "The market has not been read yet";
    ShopNotReadHint: "连上网以后会自己再试", "It tries again by itself once you are online";
    ShopByItself: "自动更新插件", "Update plugins by themselves";
    ShopByItselfHelp: "只更新从市场装的，新版本出来三天后装上。更新时插件不会关掉重来", "Only plugins from the market, three days after a version comes out. A plugin keeps going while it is updated";
    ShopCheck: "看看有没有新的", "Look for new ones";
    ShopChecked: "上次看是", "Last looked";
    ShopInstall: "安装", "Install";
    ShopUpdate: "更新", "Update";
    ShopUpdateMoved: "再点一次，仍然更新", "Press again to update anyway";
    ShopInstalled: "装好了", "Installed";
    ShopOfficial: "官方", "Official";
    ShopNotes: "这一版改了什么", "What is new";
    ShopBeta: "也要测试版", "Betas as well";
    ShopBetaHelp: "新东西来得早，也更容易出毛病", "New things come sooner and break more easily";
    GoingWaiting: "正在准备", "Getting ready";
    GoingDownloading: "正在下载", "Downloading";
    GoingInstalling: "正在装", "Installing";
    MovedRepository: "它换了代码仓库。先确认是原来的作者搬了家，再更新", "It comes from another repository now. Make sure its author moved it before you update";
    MovedSigner: "它换了签名的人。先确认是原来的作者，再更新", "Somebody else signs it now. Make sure this is still its author before you update";
    HitchOffline: "没连上，下次从断的地方接着来", "It could not be reached. It goes on from where it stopped next time";
    HitchNoMarket: "没连上市场，过一会儿自己再试", "The market could not be reached. Fuyu tries again by itself";
    HitchBehind: "这次读到的目录比手上的还旧，没有用它", "The list that came is older than the one you have and was not used";
    HitchNotTrusted: "内容和签名对不上，没有用它", "It does not match its signature and was not used";
    HitchTooOld: "市场的目录太旧了，连上网再试", "The list of the market is too old. Try again when you are online";
    HitchDamaged: "这个包坏了，没有装", "This package is damaged and was not installed";
    PluginEnabled: "允许启用", "Enabled";
    PluginRetry: "重试", "Retry";
    PluginReset: "清空搜索和筛选", "Clear search and filters";
    NoCorePlugins: "还没有装核心插件", "No core plugins installed";
    NoOtherPlugins: "还没有装第三方插件", "No community plugins installed";
    PluginNeedsNode: "缺少 Node", "Needs Node";
    PluginNeedsApp: "缺少应用", "App missing";
    PluginWaiting: "等待依赖", "Waiting";
    PluginFailed: "运行异常", "Failed";
    PluginSlowed: "已放慢", "Slowed";
    PluginStopped: "出错停用", "Stopped on error";
}


impl Word {
    pub fn runtime(runtime: fuyu_api::PluginRuntime) -> Self {
        match runtime {
            fuyu_api::PluginRuntime::Rust => Self::RustPlugin,
            fuyu_api::PluginRuntime::Node => Self::NodePlugin,
        }
    }
}
