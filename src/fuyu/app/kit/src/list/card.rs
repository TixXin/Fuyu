use gpui::{ParentElement, Styled};

use crate::{control::Outlined, glass::{SLAB_RADIUS, slab}, glint::{Light, glint_over_ring}, theme::{Theme, Tone, unit}};

const WASH: f32 = 0.10;
const LINE: f32 = 0.45;

pub(super) fn dressed<E: ParentElement + Styled>(made: E, tone: Tone, glass: bool, theme: &Theme) -> E {
    if glass {
        return made.bg(slab(theme, tone, false)).child(glint_over_ring(unit(SLAB_RADIUS), Light::slab(theme)));
    }
    match tone {
        Tone::Plain | Tone::Dim | Tone::Accent => made.bg(theme.colors.card).outlined(theme.colors.line),
        _ => made.bg(theme.wash_more(tone, WASH)).outlined(theme.thin(theme.tone(tone), LINE)),
    }
}
