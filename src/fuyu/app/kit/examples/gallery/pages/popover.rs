use app_kit::{Size, Tone, badge::Badge, button::Button, choice::Choice, popover::{How, Popover}, text::Text};
use app_kit::Opt;
use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, div, rems};

use super::{State, say, state};

fn tags(_: &mut Window, cx: &mut App) -> AnyElement {
    let all = [Opt::new("work", say(cx, "工作", "Work")), Opt::new("home", say(cx, "家里", "Home")), Opt::new("later", say(cx, "以后再说", "Some day"))];
    div()
        .flex()
        .flex_col()
        .gap(rems(8.0 / 16.0))
        .child(Text::plain("what", say(cx, "给这件事打标签", "Tag this to-do")).size(Size::S).paint(Tone::Dim))
        .child(Choice::new("tags", say(cx, "标签", "Tags"), all).multiple(true).picked(["work"]))
        .into_any_element()
}

fn session(_: &mut Window, cx: &mut App) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(rems(6.0 / 16.0))
        .child(Text::plain("name", say(cx, "修好剪贴板里的图片", "Fix images in the clipboard")).lines(2))
        .child(div().flex().gap(rems(6.0 / 16.0)).child(Badge::text("Opus")).child(Badge::text(say(cx, "等你回复", "Waiting for you")).paint(Tone::Warn)))
        .child(Text::plain("last", say(cx, "测试都过了，要不要现在提交？", "All tests pass. Should I commit now?")).size(Size::S).paint(Tone::Dim).lines(3))
        .into_any_element()
}

fn details(_: &mut Window, cx: &mut App) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(rems(10.0 / 16.0))
        .child(Text::plain("title", say(cx, "删掉这 12 条记录？", "Delete these 12 records?")).size(Size::L))
        .child(Text::plain("more", say(cx, "固定的不会删。", "Pinned ones are kept.")).paint(Tone::Dim))
        .child(div().flex().justify_end().gap(rems(8.0 / 16.0)).child(Button::new("no", say(cx, "取消", "Cancel"))).child(Button::new("yes", say(cx, "删除", "Delete")).tone(Tone::Danger)))
        .into_any_element()
}

pub fn states(_: &mut Window, _: &mut App) -> Vec<State> {
    vec![
        state("click", |_, cx| {
            let label = say(cx, "标签", "Tags");
            div().h(rems(170.0 / 16.0)).flex().items_start().child(Popover::button("tags", Button::new("open", label.clone()).icon("tag"), tags).name(label).open(true))
        }),
        state("rest the mouse on it", |_, cx| {
            let words = Text::plain("row", say(cx, "修好剪贴板里的图片", "Fix images in the clipboard"));
            div().h(rems(180.0 / 16.0)).flex().items_start().child(Popover::new("session", words, session).name(say(cx, "会话", "Session")).how(How::Hover).width(260.0).open(true))
        }),
        state("closed", |_, cx| {
            let words = Text::plain("row", say(cx, "按住看大图", "Hold to look"));
            div().flex().items_start().child(Popover::new("peek", words, session).name(say(cx, "预览", "Preview")).how(How::Hold).in_the_middle())
        }),
    ]
}

pub fn middle(_: &mut Window, _: &mut App) -> Vec<State> {
    vec![state("in the middle", |_, cx| div().h(rems(260.0 / 16.0)).child(Popover::middle("details", true, details).name(say(cx, "删除", "Delete"))))]
}
