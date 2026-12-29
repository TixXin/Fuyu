use app_kit::{
    Size, Theme,
    button::{Button, ButtonStyle},
    toast::Toast,
};
use app_shell_core::open::session::OpenedBy;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use super::Island;
use crate::words::Word;

const SLOT: f64 = 30.0;
const SAYS: &str = "island-lock";

impl Island {
    pub fn is_locked(&self) -> bool {
        self.locked
    }

    pub fn toggle_lock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.locked = !self.locked;
        if self.locked {
            self.session.cancel_close();
            self.session.stand_down();
            self.close_peek(true);
            if self.is_tucked() {
                let words = Word::LockedShut.shared(Self::theme(cx).lang);
                self.say(Toast::new(SAYS, words), window, cx);
            }
        }
        self.changed(window, cx);
    }

    pub(super) fn locked_shut(&self) -> bool {
        self.locked && !self.is_open()
    }

    pub(super) fn lets_open(&mut self, by: OpenedBy) -> bool {
        if !self.locked_shut() {
            return true;
        }
        let by_hand = !matches!(by, OpenedBy::Hover | OpenedBy::Plugin);
        if by_hand {
            self.locked = false;
        }
        by_hand
    }

    pub(super) fn lock_room(&self) -> f64 {
        if !self.locked_shut() || self.flashing() || self.shows_column() {
            return 0.0;
        }
        let sides = if self.lines.notch().is_some() { 2.0 } else { 1.0 };
        sides * SLOT * self.settings.collapsed_scale
    }

    pub(super) fn with_lock(&self, bar: AnyElement, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        if !self.locked_shut() {
            return bar;
        }
        let island = cx.weak_entity();
        let unlock = Button::icon_only("bar-unlock", "lock", Word::Unlock.text(theme.lang))
            .size(Size::S)
            .style(ButtonStyle::Plain)
            .on_press(move |window, cx| {
                drop(island.update(cx, |island, cx| island.toggle_lock(window, cx)));
            });
        if self.shows_column() {
            let below = div().absolute().bottom_0().left_0().w_full().flex().justify_center().child(unlock);
            return div().relative().child(bar).child(below).into_any_element();
        }
        let slot = px((SLOT * self.settings.collapsed_scale) as f32);
        let chip = div().w(slot).h(px(self.bar_height() as f32)).flex().flex_none().items_center().justify_center();
        let balance = self.lines.notch().map(|_| div().w(slot).flex_none());
        div().flex().items_start().children(balance).child(bar).child(chip.child(unlock)).into_any_element()
    }
}
