use gpui::{ParentElement, Styled};

use crate::{control::Outlined, glass::{slab, slab_rim}, theme::{Theme, Tone}};

const WASH: f32 = 0.10;
const LINE: f32 = 0.45;

pub(super) fn dressed<E: ParentElement + Styled>(made: E, tone: Tone, glass: bool, theme: &Theme) -> E {
    if glass {
        return made.bg(slab(theme, tone, false)).shadow(slab_rim(theme));
    }
    match tone {
        Tone::Plain | Tone::Dim | Tone::Accent => made.bg(theme.colors.card).outlined(theme.colors.line),
        _ => made.bg(theme.wash_more(tone, WASH)).outlined(theme.thin(theme.tone(tone), LINE)),
    }
}
