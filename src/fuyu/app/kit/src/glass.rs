use gpui::{Background, BoxShadow, Hsla, Rgba, Styled, black, linear_color_stop, linear_gradient, px, white};

use crate::theme::{Look, Theme, Tone};

pub(crate) const SLAB_RADIUS: f32 = 16.0;

pub fn pane(theme: &Theme) -> Hsla {
    white().opacity(if theme.look == Look::Dark { 0.11 } else { 0.42 })
}

pub fn shade(theme: &Theme) -> Hsla {
    if theme.look == Look::Dark { black().opacity(0.4) } else { white().opacity(0.55) }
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
    vec![light(0.0, 0.0, 0.6, 0.14), light(1.0, 0.5, 0.0, 0.34), light(-1.0, 1.0, 0.0, 0.18), light(0.0, 7.0, 0.0, 0.07)]
}

fn laid(top: Hsla, under: Hsla) -> Hsla {
    let (top, under) = (Rgba::from(top), Rgba::from(under));
    let left = under.a * (1.0 - top.a);
    let a = top.a + left;
    if a <= 0.0 {
        return under.into();
    }
    let mix = |top_part: f32, under_part: f32| (top_part * top.a + under_part * left) / a;
    Rgba { r: mix(top.r, under.r), g: mix(top.g, under.g), b: mix(top.b, under.b), a }.into()
}

pub(crate) fn slab(theme: &Theme, tone: Tone, over: bool) -> Hsla {
    let pane = match (theme.look, over) {
        (Look::Dark, false) => Hsla { h: 0.0, s: 0.0, l: 0.18, a: 0.28 },
        (Look::Dark, true) => Hsla { h: 0.0, s: 0.0, l: 0.26, a: 0.34 },
        (Look::Light, false) => white().opacity(0.42),
        (Look::Light, true) => white().opacity(0.58),
    };
    let share = match (tone, over) {
        (Tone::Plain | Tone::Dim, _) => return pane,
        (Tone::Warn | Tone::Danger, false) => 0.12,
        (Tone::Warn | Tone::Danger, true) => 0.16,
        (_, false) => 0.08,
        (_, true) => 0.11,
    };
    laid(theme.tone(tone).opacity(share), pane)
}

pub(crate) fn slab_rim(theme: &Theme) -> Vec<BoxShadow> {
    let dark = theme.look == Look::Dark;
    let inset = |x: f32, y: f32, color: Hsla| BoxShadow::new(px(x), px(y), color).inset();
    let glow = |y: f32| inset(0.0, y, white().opacity(if dark { 0.31 } else { 0.5 })).blur_radius(px(2.4)).spread_radius(px(-y.abs()));
    let side = black().opacity(if dark { 0.6 } else { 0.1 });
    let (near, far) = if dark { (0.26, 0.27) } else { (0.6, 0.5) };
    let line = |y: f32, share: f32| inset(0.0, y, white().opacity(share));
    let sides = if dark { vec![inset(0.5, 0.0, side), inset(-0.5, 0.0, side)] } else { vec![inset(0.0, 0.0, side).spread_radius(px(0.5))] };
    let lit = [glow(6.0), glow(-6.0), line(1.0, far), line(-1.0, far), line(0.5, near), line(-0.5, near)];
    sides.into_iter().chain(lit).collect()
}

pub trait Glassed: Styled + Sized {
    fn glassed(self, theme: &Theme, tint: Hsla) -> Self {
        self.bg(fill(tint)).shadow(gloss(theme))
    }
}

impl<E: Styled> Glassed for E {}

#[cfg(test)]
mod tests {
    use gpui::rgb;

    use super::*;
    use crate::theme::{Spec, over};

    fn apart(theme: &Theme, tone: Tone, ground: u32, seen: u32) -> f32 {
        let (made, seen) = (Rgba::from(over(slab(theme, tone, false), rgb(ground).into())), rgb(seen));
        [made.r - seen.r, made.g - seen.g, made.b - seen.b].into_iter().map(f32::abs).fold(0.0, f32::max) * 255.0
    }

    #[test]
    fn a_slab_looks_like_the_glass_it_was_measured_from() {
        let theme = Theme::new(&Spec { look: Look::Dark, ..Spec::default() });
        for (tone, ground, seen) in [(Tone::Dim, 0x1c_1a24, 0x24_232a), (Tone::Dim, 0x2d_2d3d, 0x2c_2c37), (Tone::Accent, 0x21_202a, 0x27_303d)] {
            assert!(apart(&theme, tone, ground, seen) <= 9.0, "{ground:06x} {}", apart(&theme, tone, ground, seen));
        }
    }

    #[test]
    fn a_slab_under_the_pointer_is_lighter() {
        let theme = Theme::new(&Spec { look: Look::Dark, ..Spec::default() });
        for tone in [Tone::Dim, Tone::Accent, Tone::Warn] {
            let [rest, over] = [false, true].map(|on| over(slab(&theme, tone, on), black()).l);
            assert!(over > rest, "{tone:?}");
        }
    }
}
