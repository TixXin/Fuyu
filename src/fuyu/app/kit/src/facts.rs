use gpui::{App, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, prelude::FluentBuilder};

use crate::{control::{Cut, Lettered}, theme::{Radius, Size, Theme}};

#[derive(IntoElement)]
pub struct Facts {
    items: Vec<(SharedString, SharedString)>,
}

impl Facts {
    pub const fn new(items: Vec<(SharedString, SharedString)>) -> Self {
        Self { items }
    }
}

impl RenderOnce for Facts {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        div()
            .w_full()
            .flex()
            .py(theme.space(Size::M))
            .bg(colors.sunken)
            .rounded(theme.radius(Radius::Large))
            .children(self.items.into_iter().enumerate().map(|(at, (name, value))| {
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .px(theme.space(Size::S))
                    .when(at > 0, |made| made.border_l_1().border_color(colors.line))
                    .child(div().max_w_full().cut().sized(&theme, Size::Xs).text_color(colors.dim).child(name))
                    .child(div().max_w_full().cut().sized(&theme, Size::S).font_weight(FontWeight::SEMIBOLD).child(value))
            }))
    }
}
