use app_kit::{Lang, Size, Theme, button::Button};
use gpui::{
    Context, Div, InteractiveElement, MouseButton, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, accesskit::Live, div, prelude::FluentBuilder,
};

use super::{AnswerOutcome, Card, Island, answer_words};

impl Card<'_> {
    pub(super) fn receipt(&self, theme: &Theme, cx: &Context<Island>) -> Option<Div> {
        let outcome = self.answered?;
        if self.asking.is_some() {
            return None;
        }
        let unknown = outcome == Some(AnswerOutcome::Unknown);
        let text = match (unknown, theme.lang) {
            (true, Lang::Zh) => "结果不明",
            (true, Lang::En) => "Status unknown",
            _ => answer_words(outcome, theme.lang),
        };
        let status = div()
            .id("answer-result")
            .role(Role::Status)
            .aria_label(text)
            .a11y_synthetic_children(|tree| tree.parent_node().set_live(Live::Polite))
            .text_size(theme.text_size(Size::Xs))
            .line_height(theme.line_height(Size::Xs))
            .text_color(theme.colors.dim)
            .child(text);
        let serial = self.scroll.serial;
        let query = self.scroll.query.as_ref().filter(|request| {
            unknown && request.card().matches(&self.notice.banner)
        });
        Some(div()
            .flex()
            .flex_none()
            .items_center()
            .gap(theme.space(Size::S))
            .child(status)
            .when_some(query, |row, request| {
                let label = if theme.lang == Lang::Zh { "查询" } else { "Check" };
                let name = if theme.lang == Lang::Zh { "查询答复是否已排队" } else { "Check if the reply is queued" };
                let id = SharedString::from(format!("query-answer {serial}"));
                let island = cx.weak_entity();
                let request = request.clone();
                let check = Button::new(id, label).name(name).size(Size::Xs).on_press(move |window, cx| {
                    drop(island.update(cx, |island, cx| island.check_answer(serial, &request, window, cx)));
                });
                row.child(div()
                    .id("answer-query")
                    .cursor_default()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(check))
            }))
    }
}
