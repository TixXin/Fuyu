use gpui::{Hsla, hsla};

use super::{Palette, Spec, best_on, contrast, hex, over};

const GROUND: f32 = 15.0;
const WORDS: f32 = 7.0;
const TONES: f32 = 4.5;
const LINES: f32 = 3.0;
const TINT: f32 = 0.16;
const TURNS: usize = 64;
const HIGHLIGHTS: [f32; 7] = [0.50, 0.40, 0.32, 0.24, 0.16, 0.10, 0.06];

pub(super) struct Grounds {
    dark: bool,
    all: Vec<Hsla>,
}

impl Grounds {
    fn moved(&self, color: Hsla, good: impl Fn(Hsla) -> bool) -> Hsla {
        let end = if self.dark { 1.0 } else { 0.0 };
        let at = |step: u8| Hsla { l: color.l + (end - color.l) * f32::from(step) / 100.0, a: 1.0, ..color };
        (0..=100).map(at).find(|made| good(*made)).unwrap_or_else(|| at(100))
    }

    fn clear(&self, color: Hsla, wanted: f32) -> Hsla {
        self.moved(color, |made| self.all.iter().all(|ground| contrast(made, *ground) >= wanted))
    }

    fn tone(&self, color: Hsla, surface: Hsla) -> Hsla {
        self.moved(color, |made| self.all.iter().chain([&tint(made, surface)]).all(|ground| contrast(made, *ground) >= TONES))
    }
}

pub(super) fn tint(tone: Hsla, surface: Hsla) -> Hsla {
    over(tone.opacity(TINT), surface)
}

pub(super) fn custom(color: Hsla, colors: &Palette) -> Hsla {
    let tones = [colors.accent, colors.good, colors.warn, colors.danger, colors.info];
    let all = [colors.base, colors.surface, colors.card, colors.sunken, colors.popup, colors.hover, colors.press, colors.track].into_iter().chain(tones.map(|tone| tint(tone, colors.surface))).collect();
    Grounds { dark: contrast(gpui::white(), colors.base) > contrast(gpui::black(), colors.base), all }.tone(color, colors.surface)
}

pub(super) fn palette(plain: &Palette, spec: &Spec) -> Palette {
    let dark = contrast(gpui::white(), plain.base) > contrast(gpui::black(), plain.base);
    let pole = if dark { gpui::white() } else { gpui::black() };
    let base = Grounds { dark: !dark, all: Vec::new() }.moved(plain.base, |made| contrast(pole, made) >= GROUND);
    let veil = |share: f32| over(pole.opacity(share), base);
    let lit = hsla(0.0, 0.0, 1.0, 0.85);
    let (surface, card, popup) = if dark { (veil(0.06), veil(0.06), veil(0.08)) } else { (veil(0.03), over(lit, base), over(lit, base)) };
    let (sunken, hover, press, track) = (veil(0.05), veil(0.12), veil(0.18), veil(0.18));
    let mut grounds = Grounds { dark, all: vec![base, surface, card, sunken, popup, hover, press, track] };
    let neutral = grounds.all.len();
    let accent = spec.accent.map_or(plain.accent, hex);
    let mut tones = [accent, plain.good, plain.warn, plain.danger, plain.info];
    for _ in 0..TURNS {
        let before = tones;
        grounds.all.truncate(neutral);
        grounds.all.extend(tones.map(|tone| tint(tone, surface)));
        tones = tones.map(|tone| grounds.tone(tone, surface));
        if tones == before {
            break;
        }
    }
    let [accent, good, warn, danger, info] = tones;
    let text = grounds.clear(spec.ink.map_or(plain.text, hex), WORDS);
    let quiet = |share: f32| grounds.clear(over(text.opacity(share), base), WORDS);
    let line_strong = grounds.clear(veil(0.60), TONES);
    let highlight = |tone: Hsla| {
        let made = HIGHLIGHTS.map(|share| tone.opacity(share));
        made.into_iter().find(|made| grounds.all.iter().all(|ground| contrast(text, over(*made, *ground)) >= TONES)).unwrap_or(made[made.len() - 1])
    };
    Palette {
        base,
        surface,
        card,
        sunken,
        popup,
        hover,
        press,
        line: grounds.clear(veil(0.45), LINES),
        line_strong,
        edge: grounds.clear(veil(0.45), LINES),
        edge_over: line_strong,
        edge_on: text,
        track,
        knob: text,
        text,
        dim: quiet(0.86),
        faint: quiet(0.70),
        accent,
        on_accent: best_on(accent),
        good,
        warn,
        danger,
        on_danger: best_on(danger),
        info,
        focus: accent,
        selection: highlight(accent),
        pulse: plain.pulse,
        mark: highlight(warn),
        shadow: plain.shadow,
    }
}
