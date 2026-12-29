use gpui::{App, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, prelude::FluentBuilder};

use crate::{control::{Cut, Lettered}, theme::{Radius, Size, Theme}};

#[derive(IntoElement)]
pub struct Facts {
    items: Vec<(SharedString, SharedString)>,
    stacked: bool,
}

impl Facts {
    pub const fn new(items: Vec<(SharedString, SharedString)>) -> Self {
        Self { items, stacked: false }
    }

    pub const fn stacked(mut self, stacked: bool) -> Self {
        self.stacked = stacked;
        self
    }
}

impl RenderOnce for Facts {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let stacked = self.stacked;
        div()
            .w_full()
            .flex()
            .when(stacked, |made| made.flex_col().gap(theme.space(Size::M)))
            .when(!stacked, |made| made.py(theme.space(Size::M)).bg(colors.sunken).rounded(theme.radius(Radius::Large)))
            .children(self.items.into_iter().enumerate().map(|(at, (name, value))| {
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .when(!stacked, |made| made.flex_1().items_center().px(theme.space(Size::S)))
                    .when(!stacked && at > 0, |made| made.border_l_1().border_color(colors.line))
                    .child(div().max_w_full().cut().sized(&theme, Size::Xs).text_color(colors.dim).child(name))
                    .child(div().max_w_full().cut().sized(&theme, Size::S).font_weight(FontWeight::SEMIBOLD).child(value))
            }))
    }
}
