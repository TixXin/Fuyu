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
    OldStillOpen: "另一个浮屿还开着，多半是旧版。请从它的菜单栏图标或托盘图标里退出，再打开这一个。", "Another Fuyu is still open, most likely the old version. Quit it from its menu bar or tray icon, then open this one again.";
    NoFolder: "找不到放数据的文件夹，浮屿打不开。", "Fuyu cannot open because there is no folder for its data.";
    Reopened: "浮屿刚才崩了，已经重新打开", "Fuyu crashed and has reopened";
    Later: "5 分钟后再提醒", "Remind me in 5 minutes";
    Reminder: "提醒", "Reminder";
    OneReminder: "有一条新提醒", "1 new reminder";
    MoreWait: "还有 {} 条未处理的提醒", "{} more reminders are waiting";
    Install: "要装插件「{}」吗？", "Install the plugin “{}”?";
    Replace: "要换掉已装的「{}」吗？", "Replace the installed “{}”?";
    Unchecked: "来自文件 {}，没人审过。只装信得过的人给你的。", "From the file {}. Nobody has reviewed it, so only install it if you trust who gave it to you.";
    InstallIt: "装上", "Install";
    NotNow: "不装", "Not now";
    Installed: "「{}」装好了", "“{}” is installed";
    NotInstalled: "「{}」没装上", "“{}” was not installed";
    NotAPlugin: "这个文件装不了", "This file cannot be installed";
    SeeLog: "原因写在日志里。", "The reason is in the log.";
    Damaged: "它不是插件，或者坏了。", "It is not a plugin, or it is damaged.";
    TooLarge: "它太大了。", "It is too large.";
    OfficialName: "它用了官方插件的名字，但认不出是官方出的。", "It uses the name of an official plugin but is not known to be one.";
    HasProgram: "里面夹着可以直接运行的程序。", "There is a program inside it.";
    Unreadable: "文件打不开。", "The file cannot be opened.";
    Safe: "安全模式：插件都停着", "Safe mode: plugins are off";
}
