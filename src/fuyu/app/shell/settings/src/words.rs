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
    PluginSettings: "插件设置", "Plugin settings";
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
    Settings: "设置", "Settings";
    Search: "搜索设置", "Search settings";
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
    UninstallAllAsk: "再点一次，数据找不回来", "Press again; the data cannot be recovered";
    NotDone: "没有做成", "It did not work";
    Times: "次", "times";
    StateOff: "已停用", "Off";
    StatePaused: "已暂停", "Paused";
    StateFaults: "出错太多，停了", "Stopped after errors";
    StateRevoked: "已被撤下", "Withdrawn";
    StateNotNeeded: "这台电脑用不上", "Not needed here";
    StateIdle: "待命", "Ready";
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
    HookAsk: "的审批由谁接", "approvals are taken by";
}
