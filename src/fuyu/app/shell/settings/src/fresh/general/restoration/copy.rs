use app_kit::{Lang, Tone};
use app_shell_ui::restoration::{Plan, State};
use gpui::SharedString;

use crate::Word;

pub(in crate::fresh) fn title(lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => "找回以前用过的插件",
        Lang::En => "Restore previous plugins",
    }.into()
}

pub(super) fn counts(plan: &Plan, can_install: bool, lang: Lang) -> SharedString {
    let (ready, manual) = (plan.items.len(), plan.manual);
    let listed = match (can_install, lang) {
        (true, Lang::Zh) => format!("可补装 {ready} 项"),
        (true, Lang::En) => format!("{ready} to install"),
        (false, Lang::Zh) => format!("{ready} 项暂时不能补装"),
        (false, Lang::En) => format!("{ready} can’t be installed now"),
    };
    let by_hand = match lang {
        Lang::Zh => format!("需手动找回 {manual} 项"),
        Lang::En => format!("{manual} to restore manually"),
    };
    match (ready, manual) {
        (0, _) => by_hand,
        (_, 0) => listed,
        _ => format!("{listed} · {by_hand}"),
    }.into()
}

pub(super) fn toggle(open: bool, manual_only: bool, lang: Lang) -> SharedString {
    match (open, lang) {
        (false, _) if manual_only => Word::PluginDetails.text(lang),
        (false, Lang::Zh) => "查看名单",
        (false, Lang::En) => "Review list",
        (true, Lang::Zh) => Word::ShowFewer.text(lang),
        (true, Lang::En) if manual_only => "Hide details",
        (true, Lang::En) => "Hide list",
    }.into()
}

pub(super) fn install(count: usize, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("补装 {count} 个插件"),
        Lang::En if count == 1 => "Install 1 plugin".to_owned(),
        Lang::En => format!("Install {count} plugins"),
    }.into()
}

pub(super) fn excluded(manual: usize, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("另有 {manual} 项需手动找回，不在本次补装范围内。"),
        Lang::En if manual == 1 => "1 more plugin needs manual installation and isn’t included.".to_owned(),
        Lang::En => format!("{manual} more plugins need manual installation and aren’t included."),
    }.into()
}

pub(super) fn skip(lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => "不再提示",
        Lang::En => "Don’t ask again",
    }.into()
}

pub(super) fn confirm(lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => "确认不再提示",
        Lang::En => "Stop reminders",
    }.into()
}

pub(super) fn consequence(lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => "将停止这次补装提醒。没列出的旧插件，以后也可能不再提醒。仍可手动安装。",
        Lang::En => "These reminders will stop, possibly even for old plugins not listed here. You can still install them manually.",
    }.into()
}

pub(super) fn manual(lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => "这里只显示插件数量。",
        Lang::En => "Only the plugin count is available.",
    }.into()
}

pub(super) fn unavailable(lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => "暂时不能补装。",
        Lang::En => "Installation is unavailable right now.",
    }.into()
}

pub(super) fn waiting(lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => "正在等待补装状态更新。无需重复操作。",
        Lang::En => "Waiting for a restore status update. No need to repeat this step.",
    }.into()
}

pub(super) fn disconnected(lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => "补装状态更新中断，请重开设置。",
        Lang::En => "Updates stopped. Reopen Settings to check the status.",
    }.into()
}

pub(super) fn status(state: &State, lang: Lang) -> Option<(SharedString, Tone)> {
    let (zh, en, tone) = match state {
        State::Safe => (
            "安全模式下不能补装。请正常打开浮屿后再查看。",
            "Restore is unavailable in safe mode. Reopen Fuyu normally to check again.",
            Tone::Dim,
        ),
        State::Storage => (
            "安装记录读写失败，暂时不能补装。",
            "Fuyu can’t read or save the installation record. Restore is unavailable.",
            Tone::Danger,
        ),
        State::Damaged => (
            "无法读取以前的插件设置。",
            "Fuyu can’t read your previous plugin settings to list the plugins.",
            Tone::Danger,
        ),
        State::WaitingForMarket => (
            "正在等待插件市场就绪。请检查网络连接，稍后再看。",
            "Waiting for the plugin market. Check your connection and come back later.",
            Tone::Dim,
        ),
        State::Pending => (
            "还有安装任务未结束，稍后再看补装名单。",
            "There are pending installations. Check the list again later.",
            Tone::Dim,
        ),
        State::Starting | State::Missing | State::Skipped | State::Complete | State::Ready(_) => return None,
    };
    Some((match lang { Lang::Zh => zh, Lang::En => en }.into(), tone))
}
