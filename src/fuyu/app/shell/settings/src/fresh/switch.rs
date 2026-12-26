use std::rc::Rc;

use app_kit::{Theme, Tip, Tween, unit};
use gpui::{
    App, Context, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Role,
    StatefulInteractiveElement, Styled, Window, div, px, transparent_black,
};
use serde::{Deserialize, Serialize};

use super::{FreshSettings, TOP};
use crate::Word;

const WIDE: f32 = 32.0;
const TALL: f32 = 28.0;
const EDGE: f32 = 8.0;
const AFTER_LIGHTS: f32 = 84.0;
const BAR_OPEN: f32 = 4.5;
const BAR_SHUT: f32 = 1.5;
const BAR_ON_THE_WAY_OUT: f32 = 2.5;
const PRESSED: f32 = 0.86;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Side {
    pub(super) open: bool,
    pub(super) switch_on_right: bool,
}

impl Default for Side {
    fn default() -> Self {
        Self {
            open: true,
            switch_on_right: false,
        }
    }
}

pub(super) struct Switch {
    side: Side,
    pub(super) shown: Tween,
    place: Tween,
    bar: Tween,
    squeeze: Tween,
    hovered: bool,
}

const fn flag(on: bool) -> f32 {
    if on { 1.0 } else { 0.0 }
}

impl Switch {
    pub(super) const fn new(side: Side) -> Self {
        Self {
            side,
            shown: Tween::new(flag(side.open)),
            place: Tween::new(flag(side.switch_on_right)),
            bar: Tween::new(if side.open { BAR_OPEN } else { BAR_SHUT }),
            squeeze: Tween::new(1.0),
            hovered: false,
        }
    }

    fn aim_bar(&mut self, cx: &App) {
        let bar = match (self.side.open, self.hovered) {
            (true, false) | (false, true) => BAR_OPEN,
            (true, true) => BAR_ON_THE_WAY_OUT,
            (false, false) => BAR_SHUT,
        };
        self.bar.aim(bar, cx);
    }

    fn x(&self, window: &Window, cx: &App) -> f32 {
        let left = if cfg!(target_os = "macos") {
            AFTER_LIGHTS
        } else {
            EDGE
        };
        let one = f32::from(window.rem_size()) / 16.0;
        let wide = f32::from(window.viewport_size().width) / one;
        let right = (wide - EDGE - WIDE).max(left);
        left + (right - left) * self.place.now(window, cx)
    }
}

impl FreshSettings {
    fn toggle_side(&mut self, cx: &mut Context<Self>) {
        let switch = &mut self.switch;
        switch.side.open = !switch.side.open;
        switch.shown.aim(flag(switch.side.open), cx);
        switch.hovered = false;
        switch.aim_bar(cx);
        self.keep_side(cx);
    }

    fn put_switch(&mut self, on_right: bool, cx: &mut Context<Self>) {
        if self.switch.side.switch_on_right == on_right {
            return;
        }
        self.switch.side.switch_on_right = on_right;
        self.switch.place.aim(flag(on_right), cx);
        self.keep_side(cx);
    }

    fn keep_side(&mut self, cx: &mut Context<Self>) {
        self.keep(super::SIDEBAR, self.switch.side, cx);
        cx.notify();
    }

    fn squeeze_switch(&mut self, to: f32, cx: &mut Context<Self>) {
        self.switch.squeeze.aim(to, cx);
        cx.notify();
    }

    fn switch_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "left" => self.put_switch(false, cx),
            "right" => self.put_switch(true, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn draw_switch(
        &self,
        theme: &Rc<Theme>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let colors = theme.colors;
        let switch = &self.switch;
        let (squeeze, bar) = (switch.squeeze.now(window, cx), switch.bar.now(window, cx));
        let size = |side: f32| unit(side * squeeze);
        let icon = div()
            .flex_none()
            .w(size(17.0))
            .h(size(14.0))
            .rounded(size(4.0))
            .border(size(1.4))
            .border_color(colors.dim)
            .p(size(1.3))
            .child(
                div()
                    .h_full()
                    .w(size(bar))
                    .rounded(size(1.4))
                    .bg(colors.dim),
            );
        let words = if switch.side.open {
            Word::SideHide
        } else {
            Word::SideShow
        };
        let other = if switch.side.switch_on_right {
            Word::SwitchToLeft
        } else {
            Word::SwitchToRight
        };
        let tip = format!("{}\n{}", words.text(theme.lang), other.text(theme.lang));
        div()
            .id("side-switch")
            .role(Role::Button)
            .aria_label(words.shared(theme.lang))
            .aria_expanded(switch.side.open)
            .tab_index(0)
            .occlude()
            .absolute()
            .top(unit((TOP - TALL) / 2.0))
            .left(unit(switch.x(window, cx)))
            .w(unit(WIDE))
            .h(unit(TALL))
            .rounded(unit(9.0))
            .border(px(1.5))
            .border_color(transparent_black())
            .focus_visible(move |style| style.border_color(colors.focus))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |style| style.bg(colors.hover))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.switch.hovered = *hovered;
                this.switch.aim_bar(cx);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.squeeze_switch(PRESSED, cx)),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.squeeze_switch(1.0, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.squeeze_switch(1.0, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.put_switch(!this.switch.side.switch_on_right, cx);
                    cx.stop_propagation();
                }),
            )
            .on_key_down(cx.listener(|this, event, _, cx| this.switch_key(event, cx)))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_side(cx)))
            .tip(tip.into(), theme)
            .child(icon)
    }
}
