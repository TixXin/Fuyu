use app_kit::{Paint, Size, Tone, stack::Stack, text::{Span, Text}};
use gpui::{App, ParentElement, Window};

use super::{State, say, state};

pub fn states(_: &mut Window, _: &mut App) -> Vec<State> {
    vec![
        state("sizes", |_, cx| Stack::new("s").gap(Size::Xs).children([Size::Xs, Size::S, Size::M, Size::L, Size::Xl].into_iter().enumerate().map(|(at, size)| Text::plain(("t", at), say(cx, "浮屿 Fuyu 0123", "Fuyu 浮屿 0123")).size(size)))),
        state("tones", |_, cx| {
            let words = [("平常", "Plain"), ("淡", "Dim"), ("强调", "Accent"), ("成功", "Good"), ("警告", "Warning"), ("危险", "Danger"), ("消息", "Info")];
            Stack::new("s").across().wrap(true).children(Tone::ALL.into_iter().zip(words).enumerate().map(|(at, (tone, (zh, en)))| Text::plain(("t", at), say(cx, zh, en)).paint(tone)))
        }),
        state("picked colours", |_, cx| Stack::new("s").across().wrap(true).children([0x1a_1aff, 0xff_ff33, 0x99_9999, 0xe0_4f9b].into_iter().enumerate().map(|(at, color)| Text::plain(("t", at), say(cx, "日历", "Calendar")).paint(Paint::Custom(color))))),
        state("pieces", |_, cx| {
            Text::new("t", [Span::new(say(cx, "在「", "Found in ")), Span::new(say(cx, "设置", "Settings")).bold(), Span::new(say(cx, "」里找到 ", ": ")), Span::new(say(cx, "快捷键", "hotkey")).mark(), Span::new("  "), Span::new(say(cx, "看说明", "Read more")).link("doc")]).on_link(|_, _, _| {})
        }),
        state("one line", |_, cx| Text::plain("t", say(cx, "这一行很长，放不下的时候在末尾省略，不会把右边的东西挤出去，也不会换行", "This line is long and ends with an ellipsis when there is no room left for it at all")).lines(1)),
        state("three lines, opens", |_, cx| Text::plain("t", say(cx, "超过三行的说明先收起来，点「展开」看全部。收起以后还停在原来的地方，不会跳。文字太短、放得下的时候没有这个按钮。中文和 English 混在一起时也按字换行，标点不会单独跑到行首。这里再补一句，好让它在宽的时候也超过三行，看得出省略的样子。再来一句凑够长度。", "A note longer than three lines starts closed; press the button to read all of it. It stays where it was after closing. Text that fits has no button. Mixed 中文 and English wrap by word and character. One more sentence so that it is longer than three lines even when there is a lot of room.")).lines(3)),
        state("selectable", |_, cx| Text::plain("t", say(cx, "这一段能选中、能复制", "This can be selected and copied")).selectable(true)),
    ]
}
