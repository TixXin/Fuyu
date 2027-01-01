use gpui::{App, Hsla, ParentElement, Rgba, Styled, black, white};

use crate::{control::Edged, glint::{Light, glint}, theme::{Look, Radius, Theme, Tone, glassy}};

pub(crate) const SLAB_RADIUS: f32 = 15.0;

pub fn pane(theme: &Theme) -> Hsla {
    white().opacity(if theme.look == Look::Dark { 0.16 } else { 0.5 })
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

pub(crate) fn sheet(theme: &Theme) -> Hsla {
    match theme.look {
        Look::Dark => Hsla { h: 0.0, s: 0.0, l: 0.12, a: 0.2 },
        Look::Light => white().opacity(0.4),
    }
}

pub(crate) fn lens(theme: &Theme) -> Hsla {
    match theme.look {
        Look::Dark => black().opacity(0.2),
        Look::Light => white().opacity(0.25),
    }
}

pub fn plate<E: ParentElement + Styled>(made: E, theme: &Theme, cx: &App) -> E {
    if glassy(cx) && !theme.contrast {
        made.rounded_full().glassed(theme, pane(theme))
    } else {
        made.rounded_full().bg(theme.colors.hover).edged(theme.colors.edge)
    }
}

pub trait Glassed: ParentElement + Styled + Sized {
    fn glassed(self, theme: &Theme, tint: Hsla) -> Self {
        let radius = theme.radius(Radius::Pill);
        self.rounded(radius).bg(tint).child(glint(radius, Light::pane(theme)))
    }
}

impl<E: ParentElement + Styled> Glassed for E {}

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
    fn a_button_is_the_even_grey_measured_on_black() {
        let theme = Theme::new(&Spec { look: Look::Dark, ..Spec::default() });
        let made = Rgba::from(laid(pane(&theme), black()));
        for part in [made.r, made.g, made.b] {
            assert!((part * 255.0 - 41.0).abs() < 1.5, "{made:?}");
        }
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
