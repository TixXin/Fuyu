use gpui::{Hsla, Rgba, hsla, transparent_black};

use super::{Look, Skin, Spec, best_on, contrast, hex, legible, over, strong};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub base: Hsla,
    pub surface: Hsla,
    pub card: Hsla,
    pub sunken: Hsla,
    pub popup: Hsla,
    pub hover: Hsla,
    pub press: Hsla,
    pub line: Hsla,
    pub line_strong: Hsla,
    pub edge: Hsla,
    pub edge_over: Hsla,
    pub edge_on: Hsla,
    pub track: Hsla,
    pub knob: Hsla,
    pub text: Hsla,
    pub dim: Hsla,
    pub faint: Hsla,
    pub accent: Hsla,
    pub on_accent: Hsla,
    pub good: Hsla,
    pub warn: Hsla,
    pub danger: Hsla,
    pub on_danger: Hsla,
    pub info: Hsla,
    pub focus: Hsla,
    pub selection: Hsla,
    pub mark: Hsla,
    pub shadow: Hsla,
}

fn between(one: Hsla, other: Hsla, part: f32) -> Hsla {
    let (one, other) = (Rgba::from(one), Rgba::from(other));
    let mix = |one: f32, other: f32| one + (other - one) * part;
    Rgba { r: mix(one.r, other.r), g: mix(one.g, other.g), b: mix(one.b, other.b), a: mix(one.a, other.a) }.into()
}

macro_rules! between_each {
    ($one:expr, $other:expr, $part:expr; $($name:ident)*) => {
        Palette { $($name: between($one.$name, $other.$name, $part)),* }
    };
}

impl Palette {
    pub(super) fn between(&self, other: &Self, part: f32) -> Self {
        between_each!(self, other, part; base surface card sunken popup hover press line line_strong edge edge_over edge_on track knob text dim faint accent on_accent good warn danger on_danger info focus selection mark shadow)
    }
}

struct Seeds {
    base: u32,
    ink: u32,
    accent: u32,
    good: u32,
    warn: u32,
    danger: u32,
    info: u32,
    card: f32,
    line: f32,
}

const READABLE: f32 = 4.5;
const QUIETER: f32 = 0.06;

const DARK: Seeds = Seeds { base: 0x03_0303, ink: 0xf8_f6f0, accent: 0x74_d6ff, good: 0x3a_e489, warn: 0xff_d166, danger: 0xff_7a7a, info: 0xa8_d8ea, card: 0.08, line: 0.10 };
const LIGHT: Seeds = Seeds { base: 0xf2_f2f5, ink: 0x18_181e, accent: 0x0a_6db3, good: 0x1b_7f46, warn: 0x8a_6400, danger: 0xc0_283f, info: 0x0f_766e, card: 0.05, line: 0.12 };
const ONYX_DARK: Seeds = Seeds { base: 0x00_0000, ink: 0xf3_f3f5, accent: 0x86_cbe9, good: 0x62_d66a, warn: 0xff_b656, danger: 0xec_7770, info: 0xb1_8aec, card: 0.06, line: 0.16 };
const ONYX_LIGHT: Seeds = Seeds { base: 0xf5_f8ff, ink: 0x18_191d, accent: 0x0b_6b96, good: 0x1b_7843, warn: 0x94_5200, danger: 0xb8_2d25, info: 0x6b_38b8, card: 0.05, line: 0.13 };

impl Palette {
    pub(super) fn on_glass(&self) -> Self {
        if self.text.l > self.base.l {
            return *self;
        }
        let ink = |share: f32| self.text.opacity(share);
        let firmer = |color: Hsla, share: f32| Hsla { a: color.a.max(share), ..color };
        Self { dim: firmer(self.dim, 0.90), faint: firmer(self.faint, 0.82), line: ink(0.20), line_strong: ink(0.34), hover: ink(0.10), press: ink(0.16), ..*self }
    }

    pub fn new(spec: &Spec) -> Self {
        let plain = Self::plain(spec);
        if spec.contrast { strong::palette(&plain, spec) } else { plain }
    }

    fn plain(spec: &Spec) -> Self {
        let seeds = match (spec.skin, spec.look) {
            (Skin::Default, Look::Dark) => DARK,
            (Skin::Default, Look::Light) => LIGHT,
            (Skin::Onyx, Look::Dark) => ONYX_DARK,
            (Skin::Onyx, Look::Light) => ONYX_LIGHT,
        };
        let base = hex(spec.base.unwrap_or(seeds.base));
        let white = hsla(0.0, 0.0, 1.0, 1.0);
        let black = hsla(0.0, 0.0, 0.0, 1.0);
        let ink = legible(hex(spec.ink.unwrap_or(seeds.ink)), base, 7.0);
        let light_ink = ink.l > base.l;
        let veil = |share: f32| ink.opacity(share);
        let surface = over(veil(seeds.card), base);
        let press = veil(if light_ink { 0.16 } else { 0.12 });
        let deepest = if spec.base.is_some() { over(press, surface) } else { over(veil(0.16), base) };
        let readable = |color: u32| legible(hex(color), deepest, READABLE);
        let least = if light_ink { 0.60 } else { 0.68 };
        let faint = (0..40_u8).map(|step| least + f32::from(step) * 0.01).find(|share| contrast(veil(*share), deepest) >= READABLE).unwrap_or(1.0);
        let accent = readable(spec.accent.unwrap_or(seeds.accent));
        let danger = readable(seeds.danger);
        Self {
            base,
            surface,
            card: if light_ink { veil(seeds.card) } else if base.l > 0.995 { veil(0.045) } else { white.opacity(0.85) },
            sunken: if light_ink && base.l > 0.08 { black.opacity(0.35) } else { veil(if light_ink { 0.09 } else { 0.05 }) },
            popup: if light_ink { over(veil(0.12), base) } else { over(white.opacity(0.9), base) },
            hover: veil(if light_ink { 0.10 } else { 0.07 }),
            press,
            line: veil(seeds.line),
            line_strong: veil(seeds.line * 2.2),
            edge: transparent_black(),
            edge_over: transparent_black(),
            edge_on: transparent_black(),
            track: veil(0.18),
            knob: white,
            text: ink,
            dim: veil((faint + QUIETER).clamp(0.74, 1.0)),
            faint: veil(faint),
            accent,
            on_accent: best_on(accent),
            good: readable(seeds.good),
            warn: readable(seeds.warn),
            danger,
            on_danger: best_on(danger),
            info: readable(seeds.info),
            focus: legible(accent, base, 3.0),
            selection: accent.opacity(0.32),
            mark: readable(seeds.warn).opacity(if light_ink { 0.28 } else { 0.22 }),
            shadow: black.opacity(if light_ink { 0.45 } else { 0.18 }),
        }
    }
}
