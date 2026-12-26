use app_kit::{
    Size, Theme, Tone,
    button::{Button, ButtonStyle},
    context_menu::{MenuButton, MenuGroup, MenuItem, MenuSpec},
    text::Text,
};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement, Styled, div};

use super::FreshSettings;
use crate::Word;

impl FreshSettings {
    pub(super) fn items_panel(&self, theme: &Theme, open: bool, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let stage = &self.stage;
        let board = &stage.board;
        let mut panel = div().w_full().min_w_0().flex().flex_col().gap(theme.space(Size::M));
        let title = Word::BarItems.shared(lang);
        let heading = div().id("items-title").role(Role::Heading).aria_label(title.clone())
            .min_w_0().child(Text::plain("title", title).size(Size::L).bold(true));
        panel = panel.child(heading);
        let revision = stage.revision;
        if !self.loaded {
            return panel.child(Text::plain("reading", Word::BarReading.shared(lang)).paint(Tone::Dim)).into_any_element();
        }
        if stage.unreadable || board.invalid {
            return panel.child(Text::plain("unavailable", Word::BarUnavailable.shared(lang)).paint(Tone::Warn))
                .children((!board.invalid && !board.items.is_empty()).then(|| stage.order.clone())).into_any_element();
        }
        let mut controls = div().w_full().flex().flex_wrap().items_center().gap(theme.space(Size::S));
        if !board.saved.is_empty() {
            let this = cx.weak_entity();
            let reset = Button::new(("reset-all", revision), Word::BarResetAll.shared(lang))
                .style(ButtonStyle::Ghost).size(Size::S).icon("rotate-ccw")
                .confirm(Word::BarConfirmAll.shared(lang)).disabled(stage.busy)
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        if revision == this.stage.revision {
                            this.reset_bar(window, cx);
                        }
                    });
                });
            controls = controls.child(reset);
        }
        let hint = board.hint(stage.island.is_some(), open, stage.measured.is_some());
        let can_move = board.items.iter().any(|i| board.editable(&i.id));
        if can_move && stage.feedback.is_none() && stage.detail.is_none() {
            let guide = if cfg!(target_os = "macos") { Word::BarGuideMac } else { Word::BarGuide };
            panel = panel.child(Text::plain("guide", guide.shared(lang)).paint(Tone::Dim).size(Size::S));
        }
        if let Some(hint) = hint {
            panel = panel.child(Text::plain("hint", hint.shared(lang)).size(Size::S).paint(Tone::Dim));
        }
        if let Some(id) = &stage.detail
            && let Some(item) = board.items.iter().find(|i| i.id == id.as_ref())
        {
            let title = board.title(id, lang);
            let source = board.source(item, stage.measured.as_ref(), lang);
            let text = format!("{title} · {source} · {id}");
            let this = cx.weak_entity();
            panel = panel.child(div().id("item-detail").role(Role::Status).aria_label(text.clone())
                .flex().items_start().gap(theme.space(Size::S))
                .child(div().min_w_0().flex_1().child(Text::plain("full-name", text).selectable(true)))
                .child(Button::icon_only("hide-details", "x", Word::BarClose.shared(lang)).on_press(move |_, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.stage.detail = None;
                        cx.notify();
                    });
                })));
        }
        if let Some(status) = &stage.feedback {
            let warn = matches!(status.word, Word::BarChanged | Word::BarConflict | Word::BarFailed);
            let text = status.text(board, lang);
            let mut line = div().id("bar-status").role(Role::Status).aria_label(text.clone())
                .min_h(theme.control_height(Size::S)).flex().items_center().flex_wrap().gap(theme.space(Size::M))
                .child(div().min_w_0().child(Text::plain("feedback", text).size(Size::S)
                    .paint(if warn { Tone::Warn } else { Tone::Dim })));
            if stage.undo.is_some() && !stage.busy {
                let this = cx.weak_entity();
                line = line.child(Button::new("undo-move", Word::UndoSetting.shared(lang))
                    .icon("undo-2").size(Size::S).shortcut("Ctrl+Z")
                    .on_press(move |window, cx| {
                        let _ = this.update(cx, |this, cx| {
                            if revision == this.stage.revision {
                                this.undo_bar(window, cx);
                            }
                        });
                    }));
            }
            panel = panel.child(line);
        }
        if stage.island.is_some() || !board.items.is_empty() {
            panel = panel.child(stage.order.clone());
        }
        if !stage.busy {
            let missing = board.saved.iter().filter(|i| !board.editable(&i.id))
                .map(|i| MenuItem::new(i.id.clone(), i.id.clone())).collect::<Vec<_>>();
            if !missing.is_empty() {
                let this = cx.weak_entity();
                let label = Word::BarResetMissing.shared(lang);
                let menu = MenuButton::new(("missing-items", revision), move |_, _| {
                    MenuSpec::new(Word::BarResetMissing.shared(lang), vec![MenuGroup::new(missing.clone())])
                }).icon("rotate-ccw").size(Size::S).name(label.clone()).label(label)
                    .on_pick(move |id, window, cx| {
                        let _ = this.update(cx, |this, cx| {
                            if revision == this.stage.revision {
                                this.bar_action(&id, "reset-missing", window, cx);
                            }
                        });
                    });
                controls = controls.child(menu);
            }
        }
        if !board.saved.is_empty() {
            panel = panel.child(controls);
        }
        panel.into_any_element()
    }
}
