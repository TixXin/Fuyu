use gpui::{App, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder};

use crate::{control::{Lettered, even_digits}, input::number_text, live::Live, theme::{Paint, Size, Theme, Tone}, time_text::{self, Clock}};

#[derive(Clone, Debug)]
pub enum Figure {
    Text(SharedString),
    Time(Clock),
    Live(Entity<Live>),
}

impl Figure {
    pub(crate) fn read(&self, id: impl Into<gpui::ElementId>, theme: &Theme, window: &mut Window, cx: &mut App) -> SharedString {
        match self {
            Self::Text(text) => text.clone(),
            Self::Time(clock) => time_text::read(id, clock, theme, window, cx),
            Self::Live(live) => {
                let live = live.read(cx);
                if !live.text.is_empty() {
                    return live.text.clone();
                }
                live.value.map_or_else(|| "—".into(), |value| number_text(value).into())
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Delta {
    pub text: SharedString,
    pub tone: Tone,
}

#[derive(IntoElement)]
pub struct Metric {
    id: gpui::ElementId,
    value: Figure,
    unit: SharedString,
    caption: SharedString,
    delta: Option<Delta>,
    size: Size,
    paint: Paint,
    centered: bool,
}

impl Metric {
    pub fn new(id: impl Into<gpui::ElementId>, value: Figure) -> Self {
        Self { id: id.into(), value, unit: SharedString::default(), caption: SharedString::default(), delta: None, size: Size::M, paint: Paint::default(), centered: false }
    }

    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = unit.into();
        self
    }

    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = caption.into();
        self
    }

    pub fn delta(mut self, text: impl Into<SharedString>, tone: Tone) -> Self {
        self.delta = Some(Delta { text: text.into(), tone });
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn paint(mut self, paint: impl Into<Paint>) -> Self {
        self.paint = paint.into();
        self
    }

    pub fn centered(mut self, centered: bool) -> Self {
        self.centered = centered;
        self
    }
}

impl RenderOnce for Metric {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let text = self.value.read((self.id.clone(), "wake"), &theme, window, cx);
        let size = theme.display_size(self.size);
        let small = if matches!(self.size, Size::L | Size::Xl) { Size::L } else { Size::M };
        let said = [self.caption.as_ref(), text.as_ref(), self.unit.as_ref(), self.delta.as_ref().map_or("", |delta| delta.text.as_ref())].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
        div()
            .id(self.id)
            .role(Role::Label)
            .aria_label(said)
            .min_w_0()
            .max_w_full()
            .flex()
            .flex_col()
            .when(self.centered, |made| made.items_center())
            .child(
                div()
                    .max_w_full()
                    .flex()
                    .flex_wrap()
                    .when(self.centered, |made| made.justify_center())
                    .items_baseline()
                    .gap(theme.space(Size::Xs))
                    .child(
                        div()
                            .min_w_0()
                            .max_w_full()
                            .truncate()
                            .text_size(size)
                            .line_height(size * 1.2)
                            .font_weight(FontWeight::SEMIBOLD)
                            .font_features(even_digits())
                            .text_color(theme.paint(self.paint))
                            .child(text),
                    )
                    .when(!self.unit.is_empty(), |made| made.child(div().flex_none().sized(&theme, small).text_color(theme.colors.dim).child(self.unit)))
                    .when_some(self.delta, |made, delta| made.child(div().flex_none().sized(&theme, small).font_features(even_digits()).text_color(theme.tone(delta.tone)).child(delta.text))),
            )
            .when(!self.caption.is_empty(), |made| made.child(div().max_w_full().truncate().sized(&theme, Size::S).text_color(theme.colors.dim).child(self.caption)))
    }
}

#[cfg(test)]
mod tests;
