use std::rc::Rc;

use gpui::{AnimationExt, App, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString, SpringAnimation, StatefulInteractiveElement, Styled, Toggled, Window, div, prelude::FluentBuilder};

use crate::{control::{Choose, FADED, Lettered, Outlined, Ring}, theme::{lively, Radius, Size, Theme, unit}};

const WIDE: f32 = 34.0;
const HIGH: f32 = 20.0;
const KNOB: f32 = 16.0;
const EDGE: f32 = 2.0;

#[derive(IntoElement)]
pub struct Toggle {
    id: gpui::ElementId,
    value: bool,
    label: SharedString,
    hint: SharedString,
    disabled: bool,
    bare: bool,
    on_change: Option<Choose<bool>>,
}

impl Toggle {
    pub fn new(id: impl Into<gpui::ElementId>, label: impl Into<SharedString>, value: bool) -> Self {
        Self { id: id.into(), value, label: label.into(), hint: SharedString::default(), disabled: false, bare: false, on_change: None }
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = hint.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    pub fn on_change(mut self, change: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for Toggle {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let value = self.value;
        let travel = WIDE - KNOB - EDGE * 2.0;
        let track = div()
            .flex_none()
            .relative()
            .w(unit(WIDE))
            .h(unit(HIGH))
            .rounded_full()
            .bg(if value { colors.accent } else { colors.track })
            .when(!value, |made| made.outlined(colors.edge_over))
            .child(
                div()
                    .absolute()
                    .top(unit(EDGE))
                    .size(unit(KNOB))
                    .rounded_full()
                    .bg(if value { colors.on_accent } else { colors.knob })
                    .with_spring("knob", SpringAnimation::new(theme.motion.glide()).to(if value { 1.0 } else { 0.0 }), move |knob, at| knob.left(unit(EDGE + travel * at.clamp(0.0, 1.0)))),
            );
        let change = self.on_change;
        div()
            .id(self.id)
            .when(lively(cx), |made| made.role(Role::Switch).aria_label(self.label.clone()))
            .aria_toggled(if value { Toggled::True } else { Toggled::False })
            .aria_disabled(self.disabled)
            .when(!self.hint.is_empty(), |made| made.aria_description(self.hint.clone()))
            .ring(&theme)
            .flex()
            .items_center()
            .when(!self.bare, |made| {
                made.w_full().justify_between().gap(theme.space(Size::L)).px(unit(6.0)).py(unit(4.0)).rounded(theme.radius(Radius::Medium)).child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().child(self.label.clone()))
                        .when(!self.hint.is_empty(), |made| made.child(div().sized(&theme, Size::S).text_color(colors.dim).child(self.hint))),
                )
            })
            .when(self.bare, |made| made.flex_none().rounded_full())
            .child(track)
            .when(self.disabled, |made| made.opacity(FADED))
            .when(!self.disabled && lively(cx), |made| {
                made.focusable()
                    .tab_stop(true)
                    .cursor_pointer()
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        if let Some(change) = &change {
                            change(!value, window, cx);
                        }
                    })
            })
    }
}

#[cfg(test)]
mod tests;
