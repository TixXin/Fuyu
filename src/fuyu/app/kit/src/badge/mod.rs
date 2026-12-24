use gpui::{AnimationExt, App, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};

use crate::{control::{Lettered, even_digits}, theme::{Paint, Radius, Size, Theme, Tone, best_on, unit}};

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
    keys.split('+').map(str::trim).filter(|key| !key.is_empty()).map(one_key).collect()
}

fn one_key(key: &str) -> SharedString {
    let lower = key.to_ascii_lowercase();
    #[cfg(target_os = "macos")]
    let shown = match lower.as_str() {
        "mod" | "ctrl" | "cmd" | "meta" | "win" => Some("⌘"),
        "control" => Some("⌃"),
        "alt" | "option" => Some("⌥"),
        "shift" => Some("⇧"),
        "enter" | "return" => Some("↩"),
        "backspace" => Some("⌫"),
        _ => None,
    };
    #[cfg(not(target_os = "macos"))]
    let shown = match lower.as_str() {
        "mod" | "ctrl" | "control" | "cmd" => Some("Ctrl"),
        "meta" | "win" => Some("Win"),
        "alt" | "option" => Some("Alt"),
        "shift" => Some("Shift"),
        "enter" | "return" => Some("Enter"),
        "backspace" => Some("Backspace"),
        _ => None,
    };
    let shown = shown.or(match lower.as_str() {
        "escape" | "esc" => Some("Esc"),
        "space" => Some("Space"),
        "tab" => Some("Tab"),
        "up" => Some("↑"),
        "down" => Some("↓"),
        "left" => Some("←"),
        "right" => Some("→"),
        _ => None,
    });
    shown.map_or_else(|| if key.chars().count() == 1 { key.to_uppercase().into() } else { key.to_owned().into() }, SharedString::from)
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
            } else {
                (theme.colors.dim, theme.colors.hover, theme.colors.line_strong)
            };
            div()
                .flex_none()
                .min_w(unit(17.0))
                .h(unit(17.0))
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
                Paint::Custom(_) => color.opacity(0.16),
            } };
            let front = if self.solid { best_on(color) } else if plain { theme.colors.dim } else { color };
            div()
                .flex_none()
                .min_w(unit(17.0))
                .h(unit(17.0) * theme.font_scale.max(1.0))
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
        if self.blink {
            made.with_animation("blink", theme.motion.pulse(), |made, at| made.opacity(0.35 + 0.65 * at)).into_any_element()
        } else {
            made.into_any_element()
        }
    }
}

#[cfg(test)]
mod tests;
