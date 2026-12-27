use app_kit::{Size, Tone, button::{Button, ButtonStyle}, stack::{Fill, Stack}, text::Text};
use gpui::{App, ParentElement, Window};

use super::{State, say, state};

fn row(buttons: impl IntoIterator<Item = Button>) -> Stack {
    Stack::new("s").across().wrap(true).gap(Size::M).children(buttons)
}

const STYLES: [(&str, ButtonStyle); 3] = [("plain", ButtonStyle::Plain), ("primary", ButtonStyle::Primary), ("ghost", ButtonStyle::Ghost)];

pub fn states(_: &mut Window, _: &mut App) -> Vec<State> {
    vec![
        state("styles", |_, cx| row(STYLES.map(|(id, style)| Button::new(id, say(cx, "开始", "Start")).style(style)))),
        state("danger", |_, cx| row(STYLES.map(|(id, style)| Button::new(id, say(cx, "删除", "Delete")).style(style).tone(Tone::Danger)))),
        state("tones", |_, cx| row(Tone::ALL.into_iter().enumerate().map(|(at, tone)| Button::new(("t", at), say(cx, "看看", "Look")).tone(tone)))),
        state("sizes", |_, cx| row([Size::Xs, Size::S, Size::M, Size::L, Size::Xl].into_iter().enumerate().map(|(at, size)| Button::new(("b", at), say(cx, "暂停", "Pause")).icon("pause").size(size)))),
        state("icon only", |_, cx| row([Size::Xs, Size::S, Size::M, Size::L].into_iter().enumerate().map(|(at, size)| Button::icon_only(("b", at), "ellipsis", say(cx, "更多", "More")).size(size)))),
        state("shortcut, busy, off", |_, cx| {
            row([Button::new("send", say(cx, "发送", "Send")).style(ButtonStyle::Primary).shortcut("Ctrl+Enter"), Button::new("busy", say(cx, "正在发", "Sending")).busy(true), Button::new("off", say(cx, "不能点", "Off")).disabled(true)])
        }),
        state("asks first", |_, cx| row([Button::new("clear", say(cx, "清空历史", "Clear history")).icon("trash-2").tone(Tone::Danger).confirm(say(cx, "真的清空？", "Really clear?"))])),
        state("Esc", |_, cx| {
            let a = Button::new("clear-a", say(cx, "清空甲", "Clear A")).shortcut("Ctrl+K").confirm(say(cx, "清空甲？", "Clear A?"));
            let b = Button::new("remove-b", say(cx, "移除乙", "Remove B")).confirm(say(cx, "移除乙？", "Remove B?"));
            Stack::new("cards").gap(Size::S)
                .child(Stack::new("a").fill(Fill::Card).padded(Size::Xs).child(a))
                .child(Stack::new("b").fill(Fill::Card).padded(Size::Xs).child(b))
        }),
        state("wide, long words", |_, cx| Button::new("wide", say(cx, "这个按钮上的字特别特别长，放不下的时候省略，不会撑破外面的框", "The words on this button are far too long, so they end with an ellipsis instead of breaking the frame")).wide(true)),
        state("inline help", |_, cx| {
            let help = say(cx, "关闭（暂不安装）", "Close (Not now)");
            Stack::new("inline").across().gap(Size::S)
                .child(Button::icon_only("close", "x", help.clone()).without_tooltip())
                .child(Text::plain("help", help))
        }),
    ]
}
