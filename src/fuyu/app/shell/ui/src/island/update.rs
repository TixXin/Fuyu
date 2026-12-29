use app_kit::{
    Size, Theme, Tone,
    button::{Button, ButtonStyle},
};
use gpui::{AnyElement, App, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, px};

use super::Island;

const SLOT: f64 = 30.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateCue {
    pub version: SharedString,
    pub tone: Tone,
    pub icon: &'static str,
    pub label: SharedString,
}

impl Island {
    pub fn set_update_cue(&mut self, cue: Option<UpdateCue>, window: &mut Window, cx: &mut Context<Self>) {
        if self.update_cue == cue {
            return;
        }
        self.update_cue = cue;
        self.changed(window, cx);
    }

    pub(crate) fn update_cue(&self) -> Option<&UpdateCue> {
        self.update_cue.as_ref()
    }

    pub(crate) fn ask_update(&self, cx: &mut App) {
        self.host.update_wanted(cx);
    }

    pub(super) fn update_room(&self) -> f64 {
        if self.update_cue.is_none() || self.flashing() || self.shows_column() {
            return 0.0;
        }
        let sides = if self.lines.notch().is_some() { 2.0 } else { 1.0 };
        sides * SLOT * self.settings.collapsed_scale
    }

    pub(super) fn with_update_badge(&self, bar: AnyElement, _theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(cue) = &self.update_cue else {
            return bar;
        };
        let island = cx.weak_entity();
        let badge = Button::icon_only("bar-update", cue.icon, cue.label.clone())
            .size(Size::S)
            .style(ButtonStyle::Plain)
            .tone(cue.tone)
            .on_press(move |_, cx| {
                drop(island.update(cx, |island, cx| island.ask_update(cx)));
            });
        if self.shows_column() {
            let below = div().absolute().bottom_0().left_0().w_full().flex().justify_center().child(badge);
            return div().relative().child(bar).child(below).into_any_element();
        }
        let slot = px((SLOT * self.settings.collapsed_scale) as f32);
        let chip = div().w(slot).h(px(self.bar_height() as f32)).flex().flex_none().items_center().justify_center();
        let balance = self.lines.notch().map(|_| div().w(slot).flex_none());
        div().flex().items_start().children(balance).child(bar).child(chip.child(badge)).into_any_element()
    }
}
