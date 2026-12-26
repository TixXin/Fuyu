use gpui::Hsla;

use crate::theme::{Paint, Theme, Tone, over};

#[derive(Clone, Copy)]
enum Toward {
    Same,
    Ground(f32),
    Ink(f32),
}

const SLOTS: [(Tone, Toward); 6] = [
    (Tone::Accent, Toward::Same),
    (Tone::Warn, Toward::Same),
    (Tone::Info, Toward::Ground(0.7)),
    (Tone::Good, Toward::Ink(0.55)),
    (Tone::Danger, Toward::Ground(0.7)),
    (Tone::Info, Toward::Ink(0.25)),
];

const LEVELS: [f32; 4] = [0.32, 0.54, 0.77, 1.0];

const DASHES: [&[f32]; 3] = [&[7.0, 3.0], &[2.5, 2.5], &[8.0, 2.5, 2.0, 2.5]];

pub const MOST: usize = SLOTS.len();

pub(super) fn series(theme: &Theme, at: usize, paint: Option<Paint>) -> Hsla {
    let ground = theme.colors.surface;
    if let Some(paint) = paint {
        return over(theme.paint(paint), ground);
    }
    let Some((tone, toward)) = SLOTS.get(at) else {
        return over(theme.colors.faint, ground);
    };
    let color = theme.tone(*tone);
    match toward {
        Toward::Same => color,
        Toward::Ground(share) => over(color.opacity(*share), ground),
        Toward::Ink(share) => over(theme.colors.text.opacity(*share), color),
    }
}

pub(super) fn dash(at: usize) -> &'static [f32] {
    if at < 3 { &[] } else { DASHES[(at - 3) % DASHES.len()] }
}

pub(super) fn level(theme: &Theme, level: usize) -> Hsla {
    let ground = theme.colors.surface;
    match level.checked_sub(1) {
        None => over(theme.colors.track.opacity(theme.colors.track.a * 0.6), ground),
        Some(at) => over(theme.colors.accent.opacity(LEVELS[at.min(LEVELS.len() - 1)]), ground),
    }
}
