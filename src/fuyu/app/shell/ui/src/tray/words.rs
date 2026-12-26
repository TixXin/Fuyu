use app_kit::Lang;
use app_shell_core::tray::IslandNow;
use gpui::SharedString;

words! {
    Card: "浮屿托盘卡片", "Fuyu tray card";
    Fuyu: "浮屿", "Fuyu";
    CanUpdate: "可更新", "Update";
    Settings: "设置", "Settings";
    PluginSettings: "插件设置", "Plugin settings";
    Island: "岛屿", "Island";
    Shown: "显示中", "Showing";
    ShownHint: "显示中，点一下隐藏", "Showing, click to hide";
    Hidden: "已隐藏", "Hidden";
    HiddenHint: "已隐藏，点一下显示", "Hidden, click to show";
    Behind: "在窗口下面", "Behind windows";
    BehindHint: "在窗口下面，点一下回到最前", "Behind other windows, click to bring it to the front";
    Off: "已关闭", "Off";
    OffHint: "已关闭，点一下打开", "Off, click to turn it on";
    ShowIsland: "显示岛屿", "Show island";
    HideIsland: "隐藏岛屿", "Hide island";
    Open: "打开", "Open";
    Quiet: "游戏勿扰", "Game mode";
    Autostart: "开机自启", "Launch at startup";
    AutostartMac: "登录时打开", "Open at login";
    Restart: "重启", "Restart";
    Quit: "退出", "Quit";
    Calm: "现在没什么事", "Nothing going on";
    CalmHint: "在设置里打开的插件卡片会出现在这里", "Plugin cards you turn on in Settings show up here";
    Commands: "插件命令", "Plugin commands";
    Cards: "插件卡片", "Plugin cards";
    MoreHint: "右键还有别的选项", "Right-click for more options";
}

impl Word {
    pub const fn island(now: IslandNow) -> (Self, Self) {
        match now {
            IslandNow::Shown => (Self::Shown, Self::ShownHint),
            IslandNow::Behind => (Self::Behind, Self::BehindHint),
            IslandNow::Hidden => (Self::Hidden, Self::HiddenHint),
            IslandNow::Off => (Self::Off, Self::OffHint),
        }
    }

    pub const fn starts_with_system() -> Self {
        if cfg!(target_os = "macos") {
            Self::AutostartMac
        } else {
            Self::Autostart
        }
    }

    pub fn leads(self, lang: Lang) -> SharedString {
        format!("{}…", self.text(lang)).into()
    }
}

pub fn update_to(version: &str, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("有新版本 {version}，点一下更新"),
        Lang::En => format!("Version {version} is out, click to update"),
    }
    .into()
}

pub fn version_and(version: &str, update: &str, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("{version}，{update}"),
        Lang::En => format!("{version}, {update}"),
    }
    .into()
}

pub fn turned_off(place: &str, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("已关闭，去 设置 → {place} 里打开"),
        Lang::En => format!("Off. Turn it on in Settings → {place}"),
    }
    .into()
}

pub fn open_page(page: &str, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("打开{page}"),
        Lang::En => format!("Open {page}"),
    }
    .into()
}
