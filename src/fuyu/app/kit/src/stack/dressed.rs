use std::rc::Rc;

use gpui::{AnyElement, App, IntoElement, ParentElement, RenderOnce, Styled, Window, div, linear_color_stop, linear_gradient, prelude::FluentBuilder};

use crate::theme::{Dress, Paint, Radius, Theme, scope};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Backdrop {
    pub color: Paint,
    pub to: Option<Paint>,
    pub across: bool,
    pub border: Option<Paint>,
    pub radius: Radius,
}

impl Backdrop {
    pub const fn new(color: Paint) -> Self {
        Self { color, to: None, across: false, border: None, radius: Radius::Large }
    }
}

#[derive(IntoElement)]
pub struct Dressed {
    dress: Dress,
    backdrop: Option<Backdrop>,
    grow: bool,
    child: AnyElement,
}

impl Dressed {
    pub fn new(dress: Dress, child: impl IntoElement) -> Self {
        Self { dress, backdrop: None, grow: false, child: child.into_any_element() }
    }

    pub const fn backdrop(mut self, backdrop: Option<Backdrop>) -> Self {
        self.backdrop = backdrop;
        self
    }

    pub const fn grow(mut self, grow: bool) -> Self {
        self.grow = grow;
        self
    }
}

impl RenderOnce for Dressed {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let outer = Theme::of(cx);
        let dress = Dress { base: self.backdrop.map(|backdrop| backdrop.color).or(self.dress.base), ..self.dress };
        let Some(theme) = outer.dressed(dress) else { return self.child };
        let backdrop = self.backdrop.or_else(|| self.dress.base.map(Backdrop::new));
        let ink = theme.colors.text;
        div()
            .min_w_0()
            .when(self.grow, |made| made.flex_1())
            .text_color(ink)
            .when_some(backdrop, |made, backdrop| {
                let color = outer.exact(backdrop.color);
                let made = made.rounded(outer.radius(backdrop.radius));
                let made = match backdrop.to {
                    Some(to) => made.bg(linear_gradient(
                        if backdrop.across { 90.0 } else { 180.0 },
                        linear_color_stop(color, 0.0),
                        linear_color_stop(outer.exact(to), 1.0),
                    )),
                    None => made.bg(color),
                };
                made.when_some(backdrop.border, |made, border| made.border_1().border_color(outer.exact(border)))
            })
            .child(scope(Rc::new(theme), self.child))
            .into_any_element()
    }
}
