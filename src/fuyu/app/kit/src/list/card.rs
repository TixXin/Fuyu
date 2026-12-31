use gpui::{ParentElement, Styled};

use crate::{control::Outlined, glass::{Glassed, pane}, theme::{Theme, Tone}};

const WASH: f32 = 0.10;
const LINE: f32 = 0.45;
const GLASS_WASH: f32 = 0.13;

pub(super) fn dressed<E: ParentElement + Styled>(made: E, tone: Tone, glass: bool, theme: &Theme) -> E {
    let quiet = matches!(tone, Tone::Plain | Tone::Dim);
    let line = if quiet { theme.colors.line } else { theme.thin(theme.tone(tone), LINE) };
    match (glass, quiet) {
        (true, true) => made.glassed(theme, pane(theme)),
        (true, false) => made.glassed(theme, theme.wash_more(tone, GLASS_WASH)).outlined(line),
        (false, true) => made.bg(theme.colors.card).outlined(line),
        (false, false) => made.bg(theme.wash_more(tone, WASH)).outlined(line),
    }
}
