use gpui::{BoxShadow, black, px, white};

use super::{Look, Spec, Theme};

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
                ..Spec::default()
            })
        }
    }
}
