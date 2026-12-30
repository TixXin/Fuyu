use gpui::{Background, BoxShadow, Hsla, Styled, black, linear_color_stop, linear_gradient, px, white};

use crate::theme::{Look, Theme};

const LEAST_PALE: f32 = 0.3;

pub fn thickened(opacity: f32, pale: f32) -> f32 {
    (1.0 - opacity).mul_add(LEAST_PALE * pale.clamp(0.0, 1.0), opacity)
}

pub fn pane(theme: &Theme) -> Hsla {
    white().opacity(if theme.look == Look::Dark { 0.11 } else { 0.58 })
}

pub fn fill(tint: Hsla) -> Background {
    let lit = Hsla { l: (tint.l + 0.08).min(1.0), a: (tint.a * 1.25).min(1.0), ..tint };
    let deep = Hsla { a: tint.a * 0.7, ..tint };
    linear_gradient(180.0, linear_color_stop(lit, 0.0), linear_color_stop(deep, 1.0))
}

pub fn gloss(theme: &Theme) -> Vec<BoxShadow> {
    let shine = if theme.look == Look::Dark { 1.0 } else { 1.8 };
    let light = |y: f32, blur: f32, spread: f32, alpha: f32| {
        BoxShadow::new(px(0.0), px(y), white().opacity((alpha * shine).min(1.0))).blur_radius(px(blur)).spread_radius(px(spread)).inset()
    };
    let mut shadows = vec![light(0.0, 0.0, 0.6, 0.14), light(1.0, 0.5, 0.0, 0.34), light(-1.0, 1.0, 0.0, 0.18), light(0.0, 7.0, 0.0, 0.07)];
    if theme.look == Look::Light {
        shadows.push(BoxShadow::new(px(0.0), px(0.0), black().opacity(0.16)).spread_radius(px(0.6)));
        shadows.push(BoxShadow::new(px(0.0), px(1.0), black().opacity(0.08)).blur_radius(px(2.0)));
    }
    shadows
}

pub trait Glassed: Styled + Sized {
    fn glassed(self, theme: &Theme, tint: Hsla) -> Self {
        self.bg(fill(tint)).shadow(gloss(theme))
    }
}

impl<E: Styled> Glassed for E {}
