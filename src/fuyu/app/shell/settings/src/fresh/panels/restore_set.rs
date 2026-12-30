use std::{cell::Cell, rc::Rc};

use app_kit::{
    Lang, Size, Theme,
    button::{Button, ButtonStyle},
    input::editor_focus,
    text::Text, unit,
};
use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
};

use super::restore_set_scope::{Rows, Scope};
use super::{FreshSettings, Panel, Panels, Word};
use crate::fresh::try_update::TryUpdate;

type Footer = Box<dyn Fn(bool, &mut Window, &mut App) -> AnyElement>;

#[derive(Default)]
pub(super) struct State {
    number: usize,
    shown: Option<Rc<Offer>>,
    review: bool,
    watch: Option<Subscription>,
}

struct Offer {
    number: usize,
    scope: Scope,
    touched: Cell<bool>,
    key: Cell<Option<&'static str>>,
    waiting: Cell<bool>,
}

impl State {
    pub(super) fn leave(&mut self) {
        self.shown = None;
        self.review = false;
    }

    fn discard(&mut self) {
        if let Some(old) = self.shown.take() {
            self.review |= old.touched.get() || old.waiting.get();
        }
    }

    fn bind(&mut self, scope: Scope) -> Rc<Offer> {
        self.number += 1;
        let offer = Rc::new(Offer {
            number: self.number, scope,
            touched: Cell::default(), key: Cell::default(), waiting: Cell::default(),
        });
        self.shown = Some(offer.clone());
        offer
    }
}

impl Panels {
    pub(super) fn restore_footer(&mut self, window: &Window, cx: &App) -> Option<Footer> {
        if self.panel != Panel::Changed {
            self.restore_set.leave();
            let draw = self.sidebar_footer(window, cx)?;
            return Some(Box::new(move |_, _, cx| draw(cx)));
        }
        let rows = Rc::new(Rows::read(self));
        let picked = self.changed.read(cx).picked();
        let selected = rows.selected(self, picked);
        let mut other = self.changes.clone();
        for group in &mut other {
            group.items.retain(|row| !rows.includes(&row.id));
        }
        std::mem::swap(&mut self.list.changes, &mut other);
        let previous = self.sidebar_footer(window, cx);
        self.list.changes = other;
        let back = self.back.clone();
        Some(Box::new(move |right, window, cx| {
            let actions = back.update(cx, |view, cx| {
                view.restore_actions(&rows, selected.clone(), right, window, cx)
            }).ok().flatten();
            div().w_full().flex_none().flex().flex_col()
                .children(previous.as_ref().map(|tail| tail(cx)))
                .children(actions)
                .into_any_element()
        }))
    }
}

impl FreshSettings {
    fn restore_actions(
        &mut self, rows: &Rc<Rows>, selected: Option<(SharedString, String)>, right: bool,
        window: &Window, cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.panels.restore_set.watch.is_none() {
            self.panels.restore_set.watch = Some(cx.observe(&self.sides, |view, sides, cx| {
                let sides = sides.read(cx);
                if !sides.is_open() || view.panels.restore_set.shown.as_ref().is_some_and(|offer| {
                    offer.scope.side != (sides.is_on_right(), sides.is_drawer_open())
                }) {
                    view.panels.restore_set.leave();
                }
            }));
        }
        let side = self.sides.read(cx);
        let active = side.is_open() && side.is_on_right() == right;
        let busy = self.panels.list.busy() || self.panels.look.pending();
        let mut offer = None;
        if active {
            let state = &self.panels.restore_set;
            if let Some(old) = &state.shown && old.scope.matches(self, rows, window, cx) {
                offer = Some(old.clone());
            } else {
                self.panels.restore_set.discard();
                if let Some(scope) = Scope::new(self, rows, window, cx) {
                    offer = Some(self.panels.restore_set.bind(scope));
                }
            }
        }
        if offer.as_ref().is_some_and(|shown| shown.touched.get()) {
            self.panels.restore_set.review = false;
        }
        let review = self.panels.restore_set.review && active;
        let show = !busy && !rows.ids.is_empty();
        if !review && !show {
            return None;
        }
        let lang = self.panels.lang;
        let theme = Theme::of(cx);
        let restore = cx.weak_entity();
        let revision = rows.revision;
        let notice = Word::RestoreSetReview.shared(lang);
        let actions = div().w_full().flex_none().px(unit(8.0)).py(theme.space(Size::M))
            .flex().flex_col().gap(theme.space(Size::S))
            .children(review.then(|| {
                div().id("restore-set-review").role(Role::Status).aria_label(notice.clone())
                    .child(Text::plain("review-list", notice).size(Size::S))
            }))
            .children(selected.filter(|_| show).map(|(id, name)| {
                Button::new((gpui::ElementId::from(("restore-picked", revision)), id.clone()), Word::SidebarSelected.shared(lang))
                    .wide(true).name(name).size(Size::S).style(ButtonStyle::Ghost)
                    .on_press(move |window, cx| {
                        let _ = restore.update(cx, |view, cx| view.restore_rows(revision, vec![id.clone()], window, cx));
                    })
            }))
            .children(show.then(|| button(offer, rows, lang, cx)));
        Some(actions.into_any_element())
    }

    fn accept_set(&mut self, offer: Rc<Offer>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.current_set(&offer, window, cx) || offer.waiting.replace(true) {
            self.reject_set(&offer, cx);
            return;
        }
        let writing = self.writing.clone();
        cx.spawn_in(window, async move |this, cx| {
            writing.await;
            this.try_update_in(cx, |view, window, cx| {
                if !view.current_set(&offer, window, cx) || view.writing.peek().is_none()
                    || !offer.scope.ready(view)
                {
                    view.reject_set(&offer, cx);
                    return;
                }
                view.panels.restore_set.leave();
                let rows = &offer.scope.rows;
                view.restore_rows(rows.revision, rows.ids.clone(), window, cx);
            });
        }).detach();
        cx.notify();
    }

    fn current_set(&mut self, offer: &Rc<Offer>, window: &Window, cx: &App) -> bool {
        self.panels.restore_set.shown.as_ref().is_some_and(|shown| Rc::ptr_eq(shown, offer))
            && !self.panels.sync_plugin_inputs(&self.plugin_edit)
            && offer.scope.matches(self, &Rows::read(&self.panels), window, cx)
            && !self.asking_quit && !self.options
            && !window.has_active_prompt() && !app_kit::has_open_popup(cx)
            && !super::general_restore::editing(editor_focus(window, cx), window)
    }

    fn reject_set(&mut self, offer: &Rc<Offer>, cx: &mut Context<Self>) {
        let state = &mut self.panels.restore_set;
        if state.shown.as_ref().is_some_and(|shown| Rc::ptr_eq(shown, offer)) {
            state.discard();
            state.review = true;
            cx.notify();
        }
    }
}

fn button(offer: Option<Rc<Offer>>, rows: &Rows, lang: Lang, cx: &Context<FreshSettings>) -> AnyElement {
    let count = rows.ids.len();
    let phrase = |one: Word, many: Word| {
        if count == 1 { one.text(lang).to_owned() } else { many.text(lang).replace("{}", &count.to_string()) }
    };
    let label = phrase(Word::RestoreSetOne, Word::RestoreSet);
    let ask = phrase(Word::RestoreSetAskOne, Word::RestoreSetAsk);
    let confirm = phrase(Word::RestoreSetConfirmOne, Word::RestoreSetConfirm);
    let name = |words: &str| {
        if rows.has_skipped() { format!("{words} · {}", Word::RestoreSetSkip.text(lang)) } else { words.to_owned() }
    };
    let number = offer.as_ref().map_or(0, |offer| offer.number);
    let button = Button::new(("restore-set", number), label.clone())
        .icon("rotate-ccw").wide(true).name(name(&label)).confirm(ask).confirm_name(name(&confirm));
    let Some(offer) = offer.filter(|offer| !offer.waiting.get()) else {
        return button.disabled(true).into_any_element();
    };
    let back = cx.weak_entity();
    let mouse = offer.clone();
    let keys = offer.clone();
    let lift = offer.clone();
    let escape = offer.clone();
    div().flex_none().w_full()
        .capture_any_mouse_down(move |event, _, _| {
            if event.button == MouseButton::Left {
                mouse.touched.set(true);
            }
        })
        .capture_key_down(move |event, window, cx| {
            if !matches!(event.keystroke.key.as_str(), "enter" | "space") {
                return;
            }
            if event.is_held {
                keys.key.set(None);
                window.prevent_default();
                cx.stop_propagation();
            } else if !event.keystroke.modifiers.modified() {
                keys.touched.set(true);
                keys.key.set(Some(if event.keystroke.key == "enter" { "enter" } else { "space" }));
            }
        })
        .capture_key_up(move |event, window, cx| {
            let key = event.keystroke.key.as_str();
            if matches!(key, "enter" | "space") && lift.key.take() != Some(key) {
                window.prevent_default();
                cx.stop_propagation();
            }
        })
        .child(button.on_confirm_escape(move |_, _, _| escape.touched.set(false))
            .on_press(move |window, cx| {
                let _ = back.update(cx, |view, cx| view.accept_set(offer.clone(), window, cx));
            }))
        .into_any_element()
}
