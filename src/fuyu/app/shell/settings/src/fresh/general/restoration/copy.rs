use app_kit::{Lang, Tone};
use app_shell_ui::restoration::{Plan, State};
use gpui::SharedString;

use crate::Word;

pub(super) fn title(lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => "找回以前用过的插件",
        Lang::En => "Restore previous plugins",
    }.into()
}

pub(super) fn counts(plan: &Plan, lang: Lang) -> SharedString {
    let (ready, manual) = (plan.items.len(), plan.manual);
    match lang {
        Lang::Zh => format!("可补装 {ready} 项 · 需手动找回 {manual} 项"),
        Lang::En => format!("{ready} to install · {manual} to restore manually"),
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

pub(super) fn install(lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => "补装这几项",
        Lang::En => "Install listed plugins",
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
        Lang::Zh => "浮屿将不再提醒你找回这批插件。以后需要时，请手动安装。",
        Lang::En => "Fuyu won’t remind you about these plugins again. You’ll need to install them manually later.",
    }.into()
}

pub(super) fn manual(lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => "这里只能看到数量，请手动找回这些插件。",
        Lang::En => "Only the count is available. You’ll need to restore these plugins manually.",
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
        Lang::Zh => "已提交，等待浮屿更新状态。",
        Lang::En => "Request sent. Waiting for an update from Fuyu.",
    }.into()
}

pub(super) fn disconnected(lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => "补装状态更新中断。请重新打开设置查看。",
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
            "无法读写安装记录，暂时不能补装。",
            "Fuyu can’t read or save the installation record. Restore is unavailable.",
            Tone::Danger,
        ),
        State::Damaged => (
            "无法读取以前的插件设置，没法列出要补装的插件。",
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
