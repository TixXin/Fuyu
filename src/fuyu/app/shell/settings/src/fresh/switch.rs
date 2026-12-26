use std::rc::Rc;

use app_kit::{Theme, Tip, Tween, unit};
use gpui::{
    App, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Role,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, transparent_black,
};
use serde::{Deserialize, Serialize};

use super::{FreshSettings, TOP};
use crate::Word;

const WIDE: f32 = 28.0;
const TALL: f32 = 26.0;
const ICON: (f32, f32) = (17.0, 14.0);
const ICON_ROUND: f32 = 4.0;
const EDGE: f32 = 8.0;
const STEP: f32 = WIDE + 2.0;
const AFTER_LIGHTS: f32 = 84.0;
const BAR_OPEN: f32 = 4.5;
const BAR_SHUT: f32 = 1.5;
const BAR_ON_THE_WAY_OUT: f32 = 2.5;
const PRESSED: f32 = 0.86;
const IN_TURN: f32 = 0.12;
const HELD_ON_LEFT: u8 = 3;
const HELD_ON_RIGHT: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Side {
    pub(super) open: bool,
    pub(super) on_right: bool,
}

impl Default for Side {
    fn default() -> Self {
        Self {
            open: true,
            on_right: false,
        }
    }
}

pub(super) struct Switch {
    side: Side,
    left: Tween,
    right: Tween,
    hop: Tween,
    bar: Tween,
    squeeze: Tween,
    hovered: bool,
    handle: FocusHandle,
}

const fn flag(on: bool) -> f32 {
    if on { 1.0 } else { 0.0 }
}

fn between(from: f32, to: f32, at: f32) -> f32 {
    ((at - from) / (to - from)).clamp(0.0, 1.0)
}

fn held(x: f32, theme: &Theme) -> impl IntoElement {
    div()
        .absolute()
        .top(unit((TOP - ICON.1) / 2.0))
        .left(unit(x + (WIDE - ICON.0) / 2.0))
        .w(unit(ICON.0))
        .h(unit(ICON.1))
        .rounded(unit(ICON_ROUND))
        .border_1()
        .border_dashed()
        .border_color(theme.colors.line_strong)
}

impl Switch {
    pub(super) fn new(side: Side, cx: &App) -> Self {
        Self {
            side,
            left: Tween::new(flag(side.open && !side.on_right)),
            right: Tween::new(flag(side.open && side.on_right)),
            hop: Tween::new(flag(side.on_right)),
            bar: Tween::new(if side.open { BAR_OPEN } else { BAR_SHUT }),
            squeeze: Tween::new(1.0),
            hovered: false,
            handle: cx.focus_handle().tab_index(0).tab_stop(true),
        }
    }

    pub(super) fn shown(&self, window: &Window, cx: &App) -> (f32, f32) {
        (self.left.now(window, cx), self.right.now(window, cx))
    }

    fn aim_bar(&mut self, cx: &App) {
        let bar = match (self.side.open, self.hovered) {
            (true, false) | (false, true) => BAR_OPEN,
            (true, true) => BAR_ON_THE_WAY_OUT,
            (false, false) => BAR_SHUT,
        };
        self.bar.aim(bar, cx);
    }
}

impl FreshSettings {
    fn toggle_side(&mut self, cx: &mut Context<Self>) {
        let switch = &mut self.switch;
        switch.side.open = !switch.side.open;
        let shown = flag(switch.side.open);
        if switch.side.on_right {
            switch.right.aim(shown, cx);
        } else {
            switch.left.aim(shown, cx);
        }
        switch.hovered = false;
        switch.aim_bar(cx);
        self.keep_side(cx);
    }

    fn put_side(&mut self, on_right: bool, cx: &mut Context<Self>) {
        let switch = &mut self.switch;
        if switch.side.on_right == on_right {
            return;
        }
        let was_open = std::mem::replace(&mut switch.side.open, true);
        switch.side.on_right = on_right;
        let (left, right) = (flag(!on_right), flag(on_right));
        if was_open {
            switch.left.travel(left, cx);
            switch.right.travel(right, cx);
        } else {
            switch.left.aim(left, cx);
            switch.right.aim(right, cx);
        }
        switch.hop.travel(right, cx);
        switch.hovered = false;
        switch.aim_bar(cx);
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
            "left" => self.put_side(false, cx),
            "right" => self.put_side(true, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn draw_strip(
        &self,
        theme: &Rc<Theme>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let hop = self.switch.hop.now(window, cx);
        let one = f32::from(window.rem_size()) / 16.0;
        let first = if cfg!(target_os = "macos") {
            AFTER_LIGHTS
        } else {
            EDGE
        };
        let last = f32::from(window.viewport_size().width) / one - EDGE - WIDE;
        let on_left = (0..HELD_ON_LEFT).map(|at| {
            let from = 0.25 + IN_TURN * f32::from(at);
            first + STEP * (f32::from(at + 1) - between(from, from + 0.5, hop))
        });
        let on_right = (0..HELD_ON_RIGHT).map(|at| {
            let from = 0.1 + IN_TURN * f32::from(HELD_ON_RIGHT - 1 - at);
            last - STEP * (f32::from(at) + between(from, from + 0.5, hop))
        });
        let (gone, come) = (between(0.0, 0.5, hop), between(0.5, 1.0, hop));
        div()
            .absolute()
            .inset_0()
            .children(on_left.chain(on_right).map(|x| held(x, theme)))
            .when(gone < 1.0, |made| {
                made.child(self.draw_switch(false, first, 1.0 - gone, theme, window, cx))
            })
            .when(come > 0.0, |made| {
                made.child(self.draw_switch(true, last, come, theme, window, cx))
            })
    }

    fn draw_switch(
        &self,
        on_right: bool,
        x: f32,
        landed: f32,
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
            .w(size(ICON.0))
            .h(size(ICON.1))
            .rounded(size(ICON_ROUND))
            .border(size(1.4))
            .border_color(colors.dim)
            .p(size(1.3))
            .flex()
            .when(on_right, Styled::justify_end)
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
        let other = if switch.side.on_right {
            Word::SideToLeft
        } else {
            Word::SideToRight
        };
        let tip = format!("{}\n{}", words.text(theme.lang), other.text(theme.lang));
        div()
            .id(("side-switch", usize::from(on_right)))
            .role(Role::Button)
            .aria_label(words.shared(theme.lang))
            .aria_expanded(switch.side.open)
            .occlude()
            .absolute()
            .top(unit(TOP * (landed - 1.0) + (TOP - TALL) / 2.0))
            .left(unit(x))
            .opacity(landed)
            .when(on_right == switch.side.on_right, |made| {
                made.track_focus(&switch.handle)
            })
            .w(unit(WIDE))
            .h(unit(TALL))
            .rounded(unit(8.0))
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
                    this.put_side(!this.switch.side.on_right, cx);
                    cx.stop_propagation();
                }),
            )
            .on_key_down(cx.listener(|this, event, _, cx| this.switch_key(event, cx)))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_side(cx)))
            .tip(tip.into(), theme)
            .child(icon)
    }
}
