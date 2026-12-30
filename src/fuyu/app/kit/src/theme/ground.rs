use gpui::{BoxShadow, Hsla, black, px, white};

use super::{Look, Palette, Spec, Theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ground {
    Dark,
    #[default]
    SoftDark,
    SoftLight,
    Light,
}

impl Ground {
    pub const ALL: [Self; 4] = [Self::Dark, Self::SoftDark, Self::SoftLight, Self::Light];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::SoftDark => "soft-dark",
            Self::SoftLight => "soft-light",
            Self::Light => "light",
        }
    }

    pub fn find(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|ground| ground.id() == id)
    }

    pub const fn look(self) -> Look {
        match self {
            Self::Dark | Self::SoftDark => Look::Dark,
            Self::SoftLight | Self::Light => Look::Light,
        }
    }

    pub const fn flipped(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::SoftDark => Self::SoftLight,
            Self::SoftLight => Self::SoftDark,
            Self::Light => Self::Dark,
        }
    }

    pub const fn base(self) -> u32 {
        match self {
            Self::Dark => 0x1a_191e,
            Self::SoftDark => 0x26_2628,
            Self::SoftLight => 0xf0_f0f2,
            Self::Light => 0xff_ffff,
        }
    }

    pub const fn sheet(self) -> u32 {
        match self {
            Self::Dark => 0x12_1116,
            Self::SoftDark => 0x1e_1e1f,
            Self::SoftLight => 0xff_ffff,
            Self::Light => 0xf7_f7f9,
        }
    }
}

impl Theme {
    pub fn on(&self, ground: Ground) -> Self {
        self.over(ground.look(), ground.base())
    }

    pub fn on_sheet(&self, ground: Ground) -> Self {
        self.over(ground.look(), ground.sheet())
    }

    pub fn between(&self, other: &Self, part: f32) -> Self {
        let nearer = if part < 0.5 { self } else { other };
        Self { colors: self.colors.between(&other.colors, part), ..nearer.clone() }
    }

    pub fn on_glass(&self) -> Option<Self> {
        (self.look == Look::Light && !self.contrast).then(|| Self { colors: self.colors.on_glass(), ..self.clone() })
    }

    pub fn glass_bed(&self) -> Hsla {
        if self.look == Look::Dark { white().opacity(0.022) } else { black().opacity(0.03) }
    }

    pub fn glass(&self) -> Hsla {
        if self.look == Look::Dark { white().opacity(0.0625) } else { white().opacity(0.95) }
    }

    pub fn glass_edge(&self) -> Vec<BoxShadow> {
        if self.look == Look::Light {
            return vec![BoxShadow::new(px(0.0), px(0.0), black().opacity(0.12)).blur_radius(px(2.0))];
        }
        let lit = |x: f32, y: f32, share: f32| BoxShadow::new(px(x), px(y), white().opacity(share)).blur_radius(px(1.0)).spread_radius(px(-1.0)).inset();
        vec![BoxShadow::new(px(0.0), px(8.0), white().opacity(0.025)).blur_radius(px(8.0)).inset(), lit(0.875, 1.625, 0.2625), lit(-0.875, -1.625, 0.1875)]
    }

    pub fn sheet_rim(&self) -> BoxShadow {
        let color = if self.look == Look::Dark { white() } else { black() };
        let share = if self.contrast { 0.5 } else { 0.1 };
        BoxShadow::new(px(0.0), px(0.0), color.opacity(share)).spread_radius(px(0.5))
    }

    fn over(&self, look: Look, base: u32) -> Self {
        Self {
            font: self.font.clone(),
            mono: self.mono.clone(),
            motion: self.motion,
            ..Self::new(&Spec {
                look,
                lang: self.lang,
                base: Some(base),
                font_scale: self.font_scale,
                zone: self.zone.clone(),
                contrast: self.contrast,
                ..self.source.clone()
            })
        }
    }

    pub(crate) fn tinted(mut self, base: Option<u32>, accent: Option<u32>, ink: Option<u32>) -> Self {
        if base.is_some() || accent.is_some() || ink.is_some() {
            self.source = Spec { base: base.or(self.source.base), accent: accent.or(self.source.accent), ink: ink.or(self.source.ink), ..self.source };
            self.colors = Palette::new(&self.source);
        }
        self
    }
}
