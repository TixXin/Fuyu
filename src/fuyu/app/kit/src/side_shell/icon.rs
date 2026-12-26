use gpui::{App, IntoElement, ParentElement, RenderOnce, Styled, Window, div, prelude::FluentBuilder};

use crate::{strip::Strip, theme::{Theme, unit}};

const OPEN: f32 = 4.5;
const SHUT: f32 = 1.5;
const ON_THE_WAY_OUT: f32 = 2.5;

#[derive(IntoElement)]
pub struct SideIcon {
    bar: f32,
    on_right: bool,
    scale: f32,
}

impl SideIcon {
    pub const fn new(bar: f32, on_right: bool) -> Self {
        Self { bar, on_right, scale: 1.0 }
    }

    pub const fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    pub const fn bar(open: bool, hovered: bool) -> f32 {
        match (open, hovered) {
            (true, false) | (false, true) => OPEN,
            (true, true) => ON_THE_WAY_OUT,
            (false, false) => SHUT,
        }
    }
}

impl RenderOnce for SideIcon {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = Theme::of(cx).colors.dim;
        let size = |side: f32| unit(side * self.scale);
        let (wide, high) = Strip::ICON;
        div()
            .flex_none()
            .w(size(wide))
            .h(size(high))
            .rounded(size(4.0))
            .border(size(1.4))
            .border_color(color)
            .p(size(1.3))
            .flex()
            .when(self.on_right, Styled::justify_end)
            .child(div().h_full().w(size(self.bar)).rounded(size(1.4)).bg(color))
    }
}
