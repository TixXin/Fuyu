#[cfg_attr(windows, path = "words/win.rs")]
#[cfg_attr(target_os = "macos", path = "words/mac.rs")]
mod os;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Zh,
    En,
}

impl Lang {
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
    Show: "打开岛", "Open the island";
    Restart: "重新启动", "Restart";
    Quit: "退出浮屿", "Quit Fuyu";
    KeepsCrashing: "浮屿连着崩了好几次，先不自动打开了。\n\n要用安全模式再打开一次吗？", "Fuyu crashed several times in a row, so it stopped reopening itself.\n\nOpen it once more in safe mode?";
    Stuck: "浮屿已经开着，但没有回应。它可能是用管理员身份打开的，也可能正在退出，等一会儿再试。", "Fuyu is already open but does not answer. It may be running as administrator, or it may be closing. Try again in a moment.";
    NoFolder: "找不到放数据的文件夹，浮屿打不开。", "Fuyu cannot open because there is no folder for its data.";
    Reopened: "浮屿刚才崩了，已经重新打开", "Fuyu crashed and has reopened";
    Later: "5 分钟后再提醒", "Remind me in 5 minutes";
    Safe: "安全模式：插件都停着", "Safe mode: plugins are off";
}
