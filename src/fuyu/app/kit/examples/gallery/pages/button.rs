use std::rc::Rc;

use app_kit::{Keys, Look, Size, Theme, Tone, button::{Button, ButtonStyle}, glass::{Glassed, pane}, scope, stack::{Fill, Stack}, text::Text};
use gpui::{App, ParentElement, Styled, Window, div, px};

use super::{State, say, state};

fn row(buttons: impl IntoIterator<Item = Button>) -> Stack {
    Stack::new("s").across().wrap(true).gap(Size::M).children(buttons)
}

const STYLES: [(&str, ButtonStyle); 3] = [("plain", ButtonStyle::Plain), ("primary", ButtonStyle::Primary), ("ghost", ButtonStyle::Ghost)];

pub fn states(_: &mut Window, _: &mut App) -> Vec<State> {
    vec![
        state("styles", |_, cx| row(STYLES.map(|(id, style)| Button::new(id, say(cx, "开始", "Start")).style(style)))),
        state("glass", |_, cx| {
            let theme = Theme::of(cx);
            let ground = if theme.look == Look::Dark { [0x00_0000, 0x36_383c] } else { [0xff_ffff, 0xc8_ccd8] }.map(gpui::rgb);
            div().flex().children(ground.into_iter().enumerate().map(|(at, ground)| {
                let gear = Button::icon_only(("gear", at), "settings", say(cx, "设置", "Settings"));
                let on = Button::icon_only(("lock", at), "lock", say(cx, "锁住", "Lock")).style(ButtonStyle::Primary);
                let words = div().h(theme.control_height(Size::M)).px(theme.space(Size::M)).rounded_full().flex().items_center();
                let words = words.glassed(&theme, pane(&theme)).child(Text::plain(("words", at), say(cx, "3 等你", "3 waiting")).size(Size::S));
                let line = div().p(px(12.0)).bg(ground).flex().gap(px(6.0)).child(words).child(gear).child(on);
                scope(Rc::clone(&theme), line).circles().glass(true)
            }))
        }),
        state("danger", |_, cx| row(STYLES.map(|(id, style)| Button::new(id, say(cx, "删除", "Delete")).style(style).tone(Tone::Danger)))),
        state("tones", |_, cx| row(Tone::ALL.into_iter().enumerate().map(|(at, tone)| Button::new(("t", at), say(cx, "看看", "Look")).tone(tone)))),
        state("sizes", |_, cx| row([Size::Xs, Size::S, Size::M, Size::L, Size::Xl].into_iter().enumerate().map(|(at, size)| Button::new(("b", at), say(cx, "暂停", "Pause")).icon("pause").size(size)))),
        state("icon only", |_, cx| row([Size::Xs, Size::S, Size::M, Size::L].into_iter().enumerate().map(|(at, size)| Button::icon_only(("b", at), "ellipsis", say(cx, "更多", "More")).size(size)))),
        state("shortcut, busy, off", |_, cx| {
            row([Button::new("send", say(cx, "发送", "Send")).style(ButtonStyle::Primary).shortcut("Ctrl+Enter"), Button::new("busy", say(cx, "正在发", "Sending")).busy(true), Button::new("off", say(cx, "不能点", "Off")).disabled(true)])
        }),
        state("asks first", |_, cx| row([Button::new("clear", say(cx, "清空历史", "Clear history")).icon("trash-2").tone(Tone::Danger).confirm(say(cx, "真的清空？", "Really clear?"))])),
        state("Esc", |_, cx| {
            let keep = say(cx, "保留", "Keep");
            let prompt = say(cx, "确认保留", "Keep it?");
            let a = Button::new("keep-a", keep.clone()).name(say(cx, "保留，来源甲", "Keep from source A")).shortcut("Ctrl+K")
                .confirm(prompt.clone()).confirm_name(say(cx, "确认保留，来源甲", "Confirm keeping the item from source A"));
            let b = Button::new("keep-b", keep).name(say(cx, "保留，来源乙", "Keep from source B"))
                .shortcut_hint(Keys::system_wide("Ctrl+J").shown())
                .confirm(prompt).confirm_name(say(cx, "确认保留，来源乙", "Confirm keeping the item from source B"));
            Stack::new("cards").gap(Size::S)
                .child(Stack::new("a").fill(Fill::Card).padded(Size::Xs).child(Text::plain("from-a", say(cx, "来源甲", "Source A"))).child(a))
                .child(Stack::new("b").fill(Fill::Card).padded(Size::Xs).child(Text::plain("from-b", say(cx, "来源乙 · 系统键仅作展示", "Source B · System shortcut preview"))).child(b))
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
