use app_kit::Lang;
use gpui::SharedString;

macro_rules! words {
    ($($name:ident: $zh:literal, $en:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Word { $($name),* }

        impl Word {
            pub const ALL: &'static [Self] = &[$(Self::$name),*];

            pub const fn text(self, lang: app_kit::Lang) -> &'static str {
                match (self, lang) {
                    $((Self::$name, app_kit::Lang::Zh) => $zh, (Self::$name, app_kit::Lang::En) => $en,)*
                }
            }

            pub fn shared(self, lang: app_kit::Lang) -> gpui::SharedString {
                self.text(lang).into()
            }
        }
    };
}

words! {
    Island: "浮屿", "Fuyu";
    Pages: "页面", "Pages";
    AdjustSize: "调整大小", "Resize";
    CompactSize: "紧凑", "Compact";
    NormalSize: "默认", "Default";
    LargeSize: "大", "Large";
    LeastSize: "最小", "Minimum";
    MediumSize: "适中", "Medium";
    WideSize: "宽", "Wide";
    TallSize: "高", "Tall";
    BarFits: "跟着内容", "Fits the content";
    BarFixed: "固定", "Fixed";
    BarWidthFits: "宽度跟着内容", "Width fits the content";
    ArrangeItems: "排列…", "Arrange...";
    MaxSize: "最大", "Maximum";
    ResetPosition: "回到顶部正中", "Reset position";
    MoreHeaders: "更多操作", "More actions";
    MorePages: "更多页面", "More pages";
    MoreItems: "没放下的项目", "Items that did not fit";
    Open: "展开浮屿", "Open Fuyu";
    Fold: "收起", "Close";
    Settings: "设置", "Settings";
    UpdateAvailable: "查看更新", "View update";
    PauseNotices: "暂停提醒", "Pause notifications";
    ResumeNotices: "恢复提醒", "Resume notifications";
    PauseDuringQuiet: "勿扰中，可手动暂停", "Do Not Disturb is on. Pause manually";
    EndManualPause: "取消手动暂停，勿扰仍开", "End manual pause. Do Not Disturb stays on";
    SavingPause: "正在保存提醒设置", "Saving notification settings";
    PauseConflict: "提醒设置已在别处更改", "Pause setting changed elsewhere";
    PauseInvalid: "无法读取提醒设置", "Can't read notification settings";
    PauseUnavailable: "暂时无法更改提醒设置", "Can't change notifications now";
    PauseWriteFailed: "提醒设置没保存，请重试", "Couldn't save the pause setting";
    PauseUnconfirmed: "无法确认提醒状态，请查看设置", "Couldn't confirm pause status";
    FreshSettings: "新设置", "New settings";
    Tuck: "收到屏幕边上", "Hide at the edge";
    LockOpen: "锁住展开", "Lock open";
    Unlock: "解锁", "Unlock";
    LockedShut: "已锁住，悬停不再展开", "Locked. Hovering will not open it";
    Close: "关闭", "Close";
    Pin: "固定在桌面上", "Keep open";
    Unpin: "取消固定", "Stop keeping open";
    Dismiss: "知道了", "Dismiss";
    MoreBelow: "往下还有", "More below";
    ReadToEnd: "先读到末尾", "Read to end";
    AtEndWait: "已到底，请稍候", "At end. Please wait.";
    WaitBriefly: "请稍候", "Please wait";
    AnswerDisabled: "已停用", "Disabled";
    ConfirmAgain: "再按一次确认", "Press again to confirm";
    CardKeyConflict: "快捷键冲突", "Shortcut conflict";
    CardKeyUnavailable: "快捷键不可用", "Shortcut unavailable";
    Starting: "加载中", "Loading";
    Stuck: "没反应", "Not responding";
    StuckHint: "这个插件停下了，重试会重新启动它", "This plugin has stopped. Retry starts it again.";
    Retry: "重试", "Retry";
    NoPages: "暂无可显示的页面", "No pages to show";
    NoPagesHint: "可在设置中查看页面和插件", "Check your pages and plugins in Settings.";
    PagesHidden: "所有页面都已隐藏", "All pages are hidden";
    ShowPagesHint: "在设置的「展开面板」里选要显示的页面", "Choose pages in Settings under Open panel.";
    OpenSettings: "打开设置", "Open Settings";
    PagesLeft: "页面在左翼", "Pages are in the left panel";
    PagesRight: "页面在右翼", "Pages are in the right panel";
    PagesBoth: "页面在左右两翼", "Pages are in both side panels";
    OtherPagesHidden: "其余页面已隐藏", "Other pages are hidden.";
    NoWingPages: "这一侧还没有页面", "Nothing on this side yet";
    NoWingPagesHint: "在设置里选几个插件的页面放到这里", "Pick the plugin pages to keep here in Settings";
    ChoosePages: "选页面", "Choose pages";
    HoverPreview: "悬停预览", "Hover preview";
    Now: "现在", "Now";
    NothingNow: "现在没有事", "Nothing right now";
    ArrangeGlance: "调整浮笺", "Arrange the glance";
    Tags: "等你处理的", "Waiting for you";
    TagHint: "点开看全文，往上推稍后处理", "Open to read it all, push up to put it off";
    Drops: "刚到的提醒", "New alerts";
    DropHint: "点开看全文", "Open to read it all";
    GoToWindow: "去那个窗口", "Go to that window";
    PutOff: "先放一边", "Put it off";
    TodaySummary: "今日一切就绪 · 点击展开", "All clear today - click to open";
}

pub fn same_title(index: usize, count: usize, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("同名页 {index}/{count}").into(),
        Lang::En => format!("{index} of {count} with this title").into(),
    }
}

pub fn turn_to(forward: bool, page: &str, lang: Lang) -> SharedString {
    match (lang, forward) {
        (Lang::Zh, true) => format!("下一页：{page}").into(),
        (Lang::Zh, false) => format!("上一页：{page}").into(),
        (Lang::En, true) => format!("Next page: {page}").into(),
        (Lang::En, false) => format!("Previous page: {page}").into(),
    }
}

pub fn goes_behind(keys: &str, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("岛退到窗口下面，再按 {keys} 回来").into(),
        Lang::En => format!("Going behind windows; press {keys} to bring it back").into(),
    }
}

pub fn more_banners(count: usize, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("还有 {count} 条").into(),
        Lang::En => format!("{count} more").into(),
    }
}

pub fn more_things(count: usize, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("还有 {count} 件").into(),
        Lang::En => format!("{count} more").into(),
    }
}

pub fn glance_page(at: usize, count: usize, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("第 {at} 页，共 {count} 页").into(),
        Lang::En => format!("Page {at} of {count}").into(),
    }
}

pub fn merged_title(count: usize, lang: Lang) -> String {
    match lang {
        Lang::Zh => format!("{count} 条新提醒"),
        Lang::En => format!("{count} new alerts"),
    }
}

pub fn away_for(minutes: u64, lang: Lang) -> String {
    let (hours, rest) = (minutes / 60, minutes % 60);
    match (lang, hours, rest) {
        (Lang::Zh, 0, _) => format!("你离开了 {minutes} 分钟"),
        (Lang::Zh, _, 0) => format!("你离开了 {hours} 小时"),
        (Lang::Zh, ..) => format!("你离开了 {hours} 小时 {rest} 分钟"),
        (Lang::En, 0, _) => format!("You were away for {minutes} min"),
        (Lang::En, _, 0) => format!("You were away for {hours} h"),
        (Lang::En, ..) => format!("You were away for {hours} h {rest} min"),
    }
}

pub fn close_with(label: &str, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("关闭并选择「{label}」").into(),
        Lang::En => format!("Close ({label})").into(),
    }
}

pub fn named(name: &str, text: &str, lang: Lang) -> SharedString {
    match lang {
        _ if name.is_empty() => text.to_owned().into(),
        _ if text.is_empty() => name.to_owned().into(),
        Lang::Zh => format!("{name}：{text}").into(),
        Lang::En => format!("{name}: {text}").into(),
    }
}

pub fn hidden_items(count: usize, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("还有 {count} 项没放下").into(),
        Lang::En if count == 1 => "1 more item".into(),
        Lang::En => format!("{count} more items").into(),
    }
}

pub fn date_text(month: u32, day: u32, weekday: usize, lang: Lang) -> SharedString {
    const ZH_DAYS: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
    const EN_DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    const EN_MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let day_index = weekday.min(6);
    match lang {
        Lang::Zh => format!("{month}月{day}日 {}", ZH_DAYS[day_index]).into(),
        Lang::En => {
            let month_index = month.saturating_sub(1).min(11) as usize;
            format!("{}, {} {day}", EN_DAYS[day_index], EN_MONTHS[month_index]).into()
        }
    }
}
