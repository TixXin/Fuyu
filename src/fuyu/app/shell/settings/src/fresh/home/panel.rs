use app_kit::{
    Size, Theme, Tone,
    button::{Button, ButtonStyle},
    text::Text,
};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement, Styled, Window, div};

use super::{super::undo::UndoOf, FreshSettings};
use crate::Word;

impl FreshSettings {
    fn items_head(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let stage = &self.stage;
        let board = &stage.board;
        let revision = stage.revision;
        let choice = self.stage_choice(lang, window, cx);
        let is_short = choice.is_some();
        let title = Word::BarItems.shared(lang);
        let is_usable = self.loaded && !stage.unreadable && !board.invalid;
        let can_move = is_usable && board.items.iter().any(|item| board.editable(&item.id));
        let mut head = div().w_full().min_w_0().min_h(theme.control_height(Size::M)).flex().items_center().gap(theme.space(Size::S))
            .child(div().id("items-title").role(Role::Heading).aria_label(title.clone()).flex_none()
                .child(Text::plain("title", title).size(Size::L).bold(true)))
            .child(div().flex_1().min_w_0().pl(theme.space(Size::S))
                .children((can_move && !is_short).then(|| Text::plain("tip", Word::BarTip.shared(lang)).size(Size::S).paint(Tone::Dim).lines(1))));
        if !is_usable || stage.busy || stage.island.is_none() {
            return head.children(choice).into_any_element();
        }
        if stage.has_undo() {
            let this = cx.weak_entity();
            head = head.child(Button::undo("undo-move", Word::UndoSetting.shared(lang), self.undo_keys(UndoOf::Bar, cx))
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        if revision == this.stage.revision {
                            this.undo_bar(window, cx);
                        }
                    });
                }));
        }
        let missing = board.saved.iter().filter(|item| self.is_missing(item)).count();
        if missing > 0 {
            let this = cx.weak_entity();
            head = head.child(Button::new(("clear-missing", revision), Word::BarClearMissing.text(lang).replace("{}", &missing.to_string()))
                .icon("unplug").style(ButtonStyle::Ghost).size(Size::S)
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        if revision == this.stage.revision {
                            this.clear_missing(window, cx);
                        }
                    });
                }));
        }
        if !board.saved.is_empty() {
            let this = cx.weak_entity();
            head = head.child(Button::new(("reset-all", revision), Word::BarResetAll.shared(lang))
                .style(ButtonStyle::Ghost).size(Size::S)
                .confirm(Word::BarConfirmAll.shared(lang))
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        if revision == this.stage.revision {
                            this.reset_bar(window, cx);
                        }
                    });
                }));
        }
        head.children(choice).into_any_element()
    }

    pub(super) fn items_panel(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let stage = &self.stage;
        let board = &stage.board;
        let panel = div().w_full().min_w_0().flex().flex_col().gap(theme.space(Size::S)).child(self.items_head(theme, window, cx));
        if !self.loaded {
            return panel.child(Text::plain("reading", Word::BarReading.shared(lang)).paint(Tone::Dim)).into_any_element();
        }
        if stage.unreadable || board.invalid {
            return panel.child(Text::plain("unavailable", Word::BarUnavailable.shared(lang)).paint(Tone::Warn))
                .children((!board.invalid && !board.items.is_empty()).then(|| stage.order.clone())).into_any_element();
        }
        let hint = board.hint(stage.island.is_some())
            .map(|hint| Text::plain("hint", hint.shared(lang)).size(Size::S).paint(Tone::Dim));
        let detail = stage.detail.as_ref().and_then(|id| {
            let item = board.items.iter().find(|item| item.id == id.as_ref())?;
            let text = format!("{} · {} · {id}", board.title(id, lang), board.source(item, stage.measured.as_ref(), &self.known.facts, lang));
            let this = cx.weak_entity();
            Some(div().id("item-detail").role(Role::Status).aria_label(text.clone())
                .flex().items_start().gap(theme.space(Size::S))
                .child(div().min_w_0().flex_1().child(Text::plain("full-name", text).size(Size::S).selectable(true)))
                .child(Button::icon_only("hide-details", "x", Word::BarClose.shared(lang)).size(Size::S).on_press(move |_, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.stage.detail = None;
                        cx.notify();
                    });
                })))
        });
        let trouble = stage.feedback.as_ref()
            .filter(|status| matches!(status.word, Word::BarChanged | Word::BarConflict | Word::BarFailed))
            .map(|status| {
                let text = status.text(board, stage.is_vertical(), lang);
                let this = cx.weak_entity();
                let again = status.can_retry().then(|| {
                    Button::new("retry-bar", Word::RetrySetting.shared(lang)).size(Size::S).on_press(move |window, cx| {
                        let _ = this.update(cx, |this, cx| this.retry_bar(window, cx));
                    })
                });
                div().id("bar-status").role(Role::Status).aria_label(text.clone())
                    .flex().items_center().gap(theme.space(Size::S))
                    .child(div().min_w_0().flex_1().child(Text::plain("feedback", text).size(Size::S).paint(Tone::Warn)))
                    .children(again)
            });
        panel.children(hint).children(detail).children(trouble)
            .children((stage.island.is_some() || !board.items.is_empty()).then(|| stage.order.clone()))
            .children((!stage.idle.is_empty() && !self.bare).then(|| div().w_full().pt(theme.space(Size::M)).child(self.form.clone())))
            .into_any_element()
    }
}
