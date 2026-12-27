use std::rc::Rc;

use gpui::{App, ElementId, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, transparent_black};

use crate::{control::{Choose, Tip, by_keyboard}, icon::Icon, strip::RESTING, theme::{Size, Theme, Tone, lively, unit}, tween::Tween};

const DOT: f32 = 34.0;
const APART: f32 = 4.0;
const AROUND: f32 = 3.0;

#[derive(Clone, Debug)]
struct Side {
    id: SharedString,
    name: SharedString,
    icon: &'static str,
}

#[derive(IntoElement)]
pub struct Capsule {
    id: ElementId,
    name: SharedString,
    options: Vec<Side>,
    picked: SharedString,
    on_pick: Option<Choose<SharedString>>,
}

impl Capsule {
    pub const HEIGHT: f32 = DOT + AROUND * 2.0;

    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self { id: id.into(), name: name.into(), options: Vec::new(), picked: SharedString::default(), on_pick: None }
    }

    pub const fn wide(options: u8) -> f32 {
        (DOT + APART) * options as f32 - APART + AROUND * 2.0
    }

    pub fn option(mut self, id: impl Into<SharedString>, name: impl Into<SharedString>, icon: &'static str) -> Self {
        self.options.push(Side { id: id.into(), name: name.into(), icon });
        self
    }

    pub fn picked(mut self, id: impl Into<SharedString>) -> Self {
        self.picked = id.into();
        self
    }

    pub fn on_pick(mut self, pick: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(pick));
        self
    }
}

impl RenderOnce for Capsule {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, name, options, picked, on_pick } = self;
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let at = options.iter().position(|option| option.id == picked).unwrap_or(0);
        let state = window.use_keyed_state((id.clone(), "at"), cx, |_, cx| (Tween::new(at as f32), cx.focus_handle()));
        state.update(cx, |state, cx| state.0.aim(at as f32, cx));
        let (slid, handle) = (state.read(cx).0.now(window, cx), state.read(cx).1.clone());
        let ringed = by_keyboard(&handle, window);
        let dot = div()
            .absolute()
            .top(unit(AROUND))
            .left(unit(AROUND + (DOT + APART) * slid))
            .size(unit(DOT))
            .rounded_full()
            .bg(theme.glass())
            .shadow(theme.glass_edge())
            .border(px(1.5))
            .border_color(if ringed { colors.focus } else { transparent_black() });
        let ids: Vec<_> = options.iter().map(|option| option.id.clone()).collect();
        let by_key = on_pick.clone();
        div()
            .id(id)
            .role(Role::TabList)
            .aria_label(name)
            .track_focus(&handle.tab_index(0).tab_stop(lively(cx)))
            .occlude()
            .relative()
            .flex_none()
            .h(unit(Self::HEIGHT))
            .p(unit(AROUND))
            .rounded_full()
            .bg(theme.glass_bed())
            .flex()
            .gap(unit(APART))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                let to = match event.keystroke.key.as_str() {
                    "left" => at.checked_sub(1),
                    "right" => Some(at + 1),
                    _ => return,
                };
                cx.stop_propagation();
                if let (Some(id), Some(pick)) = (to.and_then(|to| ids.get(to)), &by_key) {
                    pick(id.clone(), window, cx);
                }
            })
            .child(dot)
            .children(options.into_iter().enumerate().map(|(index, option)| {
                let (is_picked, pick, id) = (index == at, on_pick.clone(), option.id.clone());
                div()
                    .id(option.id)
                    .role(Role::Tab)
                    .aria_label(option.name.clone())
                    .aria_selected(is_picked)
                    .group("option")
                    .flex_none()
                    .size(unit(DOT))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .opacity(if is_picked { 1.0 } else { RESTING })
                    .when(!is_picked, |made| made.hover(|style| style.opacity(1.0)))
                    .active(|style| style.opacity(0.5))
                    .when_some(pick, |made, pick| made.on_click(move |_, window, cx| pick(id.clone(), window, cx)))
                    .tip(option.name, &theme)
                    .child(Icon::new(option.icon).size(Size::M).paint(if is_picked { Tone::Plain } else { Tone::Dim }))
            }))
    }
}

#[cfg(test)]
mod tests;
