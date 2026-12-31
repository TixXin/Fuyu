mod color;
mod fonts;
mod ground;
mod motion;
pub mod openings;
mod palette;
mod scale;
mod scope;
mod strong;

use std::rc::Rc;

use gpui::{App, Hsla, SharedString};

pub(crate) use color::best_on;
pub use color::{contrast, hex, legible, over};
pub use fonts::with_latin_letters;
pub use ground::Ground;
pub use motion::Motion;
pub(crate) use motion::{ease_out, slide, travel};
pub use palette::Palette;
pub use scale::{Radius, Size, unit};
pub use scope::{PopupStack, Scope, glassy, has_open_popup, lively, scope};
pub(crate) use scope::{Area, area, circles, layer, popup_layer, popups, pressed_layer};

use crate::words::Lang;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Skin {
    #[default]
    Default,
    Onyx,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Dim,
    Accent,
    Good,
    Warn,
    Danger,
    Info,
}

impl Tone {
    pub const ALL: [Self; 7] = [Self::Plain, Self::Dim, Self::Accent, Self::Good, Self::Warn, Self::Danger, Self::Info];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Tone(Tone),
    Custom(u32),
    Pair { light: u32, dark: u32 },
}

impl Default for Paint {
    fn default() -> Self {
        Self::Tone(Tone::Plain)
    }
}

impl From<Tone> for Paint {
    fn from(tone: Tone) -> Self {
        Self::Tone(tone)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub look: Look,
    pub skin: Skin,
    pub lang: Lang,
    pub base: Option<u32>,
    pub ink: Option<u32>,
    pub accent: Option<u32>,
    pub font: Option<SharedString>,
    pub font_scale: f32,
    pub zone: Option<SharedString>,
    pub contrast: bool,
}

impl Default for Spec {
    fn default() -> Self {
        Self {
            look: Look::Dark,
            skin: Skin::Default,
            lang: Lang::Zh,
            base: None,
            ink: None,
            accent: None,
            font: None,
            font_scale: 1.0,
            zone: None,
            contrast: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    source: Spec,
    pub look: Look,
    pub skin: Skin,
    pub lang: Lang,
    pub colors: Palette,
    pub motion: Motion,
    pub font: SharedString,
    pub mono: SharedString,
    pub font_scale: f32,
    pub zone: Option<SharedString>,
    pub contrast: bool,
}

impl Theme {
    pub fn new(spec: &Spec) -> Self {
        Self {
            source: spec.clone(),
            look: spec.look,
            skin: spec.skin,
            lang: spec.lang,
            colors: Palette::new(spec),
            motion: Motion::STANDARD,
            font: spec.font.clone().unwrap_or_else(|| scale::UI_FONT.into()),
            mono: scale::MONO_FONT.into(),
            font_scale: if spec.font_scale.is_finite() { spec.font_scale.clamp(0.85, 1.25) } else { 1.0 },
            zone: spec.zone.clone(),
            contrast: spec.contrast,
        }
    }

    pub fn with_look(&self, look: Look) -> Self {
        let mut made = self.clone();
        if look != self.look {
            made.look = look;
            made.source.look = look;
            made.colors = Palette::new(&made.source);
        }
        made
    }

    pub fn of(cx: &App) -> Rc<Self> {
        scope::current(cx)
    }

    pub fn installed(cx: &App) -> Rc<Self> {
        scope::installed(cx)
    }

    pub fn install(self, cx: &mut App) {
        scope::install(Rc::new(self), cx);
    }

    pub fn paint(&self, paint: Paint) -> Hsla {
        match paint {
            Paint::Tone(tone) => self.tone(tone),
            Paint::Custom(color) if self.contrast => strong::custom(hex(color), &self.colors),
            Paint::Custom(color) => legible(hex(color), self.colors.surface, 4.5),
            Paint::Pair { light, dark } => self.paint(Paint::Custom(self.pick(light, dark))),
        }
    }

    fn pick(&self, light: u32, dark: u32) -> u32 {
        if self.look == Look::Dark { dark } else { light }
    }

    pub fn exact(&self, paint: Paint) -> Hsla {
        match paint {
            Paint::Tone(tone) => self.tone(tone),
            Paint::Custom(color) => hex(color),
            Paint::Pair { light, dark } => hex(self.pick(light, dark)),
        }
    }

    pub fn tone(&self, tone: Tone) -> Hsla {
        let colors = &self.colors;
        match tone {
            Tone::Plain => colors.text,
            Tone::Dim => colors.dim,
            Tone::Accent => colors.accent,
            Tone::Good => colors.good,
            Tone::Warn => colors.warn,
            Tone::Danger => colors.danger,
            Tone::Info => colors.info,
        }
    }

    pub fn fill(&self, tone: Tone) -> Hsla {
        match tone {
            Tone::Plain => self.colors.accent,
            other => self.tone(other),
        }
    }

    pub fn wash(&self, tone: Tone) -> Hsla {
        match tone {
            Tone::Plain | Tone::Dim => self.colors.hover,
            other if self.contrast => strong::tint(self.tone(other), self.colors.surface),
            other => self.tone(other).opacity(if self.look == Look::Dark { 0.16 } else { 0.10 }),
        }
    }

    pub(crate) fn thin(&self, color: Hsla, share: f32) -> Hsla {
        if self.contrast { color } else { color.opacity(share) }
    }

    pub(crate) fn wash_more(&self, tone: Tone, share: f32) -> Hsla {
        if self.contrast { self.wash(tone) } else { self.tone(tone).opacity(share) }
    }

    pub(crate) fn rim(&self, color: Hsla) -> Hsla {
        if self.contrast { color } else { gpui::transparent_black() }
    }
}

#[cfg(test)]
mod tests;
