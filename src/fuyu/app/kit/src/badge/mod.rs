use gpui::{AnimationExt, App, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};

pub use crate::shortcut::{Keys, measuring, with_digit};
use crate::{control::{Lettered, even_digits}, theme::{Paint, Radius, Size, Theme, Tone, best_on, unit}};

#[cfg(target_os = "macos")]
pub(crate) mod mac;

#[derive(Clone, Debug, PartialEq)]
pub enum BadgeKind {
    Text(SharedString),
    Count(u32),
    Dot,
    Key(SharedString),
}

#[derive(IntoElement)]
pub struct Badge {
    kind: BadgeKind,
    paint: Paint,
    solid: bool,
    blink: bool,
}

pub fn count_text(count: u32) -> SharedString {
    if count > 99 { "99+".into() } else { count.to_string().into() }
}

pub fn key_text(keys: &str) -> Vec<SharedString> {
    Keys::in_window(keys).caps()
}

impl Badge {
    pub fn new(kind: BadgeKind) -> Self {
        Self { kind, paint: Paint::default(), solid: false, blink: false }
    }

    pub fn text(text: impl Into<SharedString>) -> Self {
        Self::new(BadgeKind::Text(text.into()))
    }

    pub fn paint(mut self, paint: impl Into<Paint>) -> Self {
        self.paint = paint.into();
        self
    }

    pub fn solid(mut self) -> Self {
        self.solid = true;
        self
    }

    pub fn blink(mut self, blink: bool) -> Self {
        self.blink = blink;
        self
    }
}

impl RenderOnce for Badge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let color = theme.paint(self.paint);
        let plain = matches!(self.paint, Paint::Tone(Tone::Plain | Tone::Dim));
        let cap = |text: SharedString| {
            let (front, back, edge) = if self.solid {
                let front = best_on(color);
                (front, front.opacity(0.12), front.opacity(0.45))
            } else if plain {
                (theme.colors.dim, theme.colors.hover, theme.colors.line_strong)
            } else {
                let wash = match self.paint {
                    Paint::Tone(tone) => theme.wash(tone),
                    Paint::Custom(_) | Paint::Picked { .. } => color.opacity(0.16),
                };
                (color, wash, color)
            };
            div()
                .flex_none()
                .min_w(theme.grown(17.0))
                .h(theme.grown(17.0))
                .px(unit(4.0))
                .flex()
                .items_center()
                .justify_center()
                .sized(&theme, Size::Xs)
                .rounded(unit(4.0))
                .border_1()
                .border_color(edge)
                .bg(back)
                .text_color(front)
                .child(text)
        };
        let label = |text: SharedString| {
            let back = if self.solid { color } else { match self.paint {
                Paint::Tone(tone) => theme.wash(tone),
                Paint::Custom(_) | Paint::Picked { .. } => color.opacity(0.16),
            } };
            let front = if self.solid { best_on(color) } else if plain { theme.colors.dim } else { color };
            div()
                .flex_none()
                .min_w(unit(17.0))
                .h(theme.grown(17.0))
                .px(unit(5.0))
                .flex()
                .items_center()
                .justify_center()
                .whitespace_nowrap()
                .sized(&theme, Size::Xs)
                .font_weight(FontWeight::MEDIUM)
                .rounded(theme.radius(Radius::Pill))
                .bg(back)
                .text_color(front)
                .child(text)
        };
        let made = match self.kind {
            BadgeKind::Text(text) => label(text),
            BadgeKind::Count(count) => label(count_text(count)).font_features(even_digits()),
            BadgeKind::Dot => div().flex_none().size(unit(7.0)).rounded_full().bg(if plain { theme.colors.faint } else { color }),
            BadgeKind::Key(keys) => div().flex_none().flex().gap(unit(3.0)).children(key_text(&keys).into_iter().map(cap)),
        };
        if self.blink && !cx.reduce_motion() && crate::theme::lively(cx) {
            made.with_animation("blink", theme.motion.pulse(), |made, at| made.opacity(0.35 + 0.65 * at)).into_any_element()
        } else {
            made.into_any_element()
        }
    }
}

#[cfg(test)]
mod tests;
