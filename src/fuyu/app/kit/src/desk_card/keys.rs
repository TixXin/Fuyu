use std::rc::Rc;

use gpui::{App, Div, ElementId, InteractiveElement, IntoElement, ParentElement, Role, Stateful, StatefulInteractiveElement, Styled, Window, accesskit::Action, div, prelude::FluentBuilder};

use super::{Dock, ROUND, Spot, dock};
use crate::{control::{FADED, Ring, plain_key}, theme::{Theme, layer, popups, scope, unit}};

pub(super) fn button(id: impl Into<ElementId>, spot: Spot, cx: &App) -> Stateful<Div> {
    let Spot { at, name, press } = spot;
    let stack = popups(cx).filter(|_| layer(cx) == 0);
    let activate = move |window: &mut Window, cx: &mut App| {
        if !cx.has_active_drag() && !stack.as_ref().is_some_and(|stack| stack.is_open()) {
            press(window, cx);
        }
    };
    let click = activate.clone();
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(name)
        .absolute()
        .left(at.left())
        .top(at.top())
        .w(at.size.width)
        .h(at.size.height)
        .cursor_pointer()
        .on_a11y_action(Action::Click, move |_, window, cx| activate(window, cx))
        .on_click(move |_, window, cx| click(window, cx))
}

pub(super) fn body(spot: Spot, keyboard: bool, theme: &Theme, cx: &App) -> impl IntoElement + use<> {
    button("spot", spot, cx).when(keyboard, |made| {
        made.focusable()
            .tab_stop(true)
            .rounded(unit(ROUND))
            .ring(theme)
            .capture_key_down(|event, window, cx| {
                if event.is_held && matches!(plain_key(event), Some("enter" | "space")) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
    })
}

pub(super) fn inactive(mut dock: Dock, theme: Rc<Theme>) -> impl IntoElement {
    dock.on_pick = None;
    let guard = div().absolute().bottom_0().left_0().w_full().h(unit(dock::HIGH)).cursor_default();
    let bar = div().id("read-only-dock").role(Role::Group).aria_disabled(true)
        .absolute().inset_0().opacity(FADED).child(dock).child(guard);
    scope(theme, bar).still()
}
