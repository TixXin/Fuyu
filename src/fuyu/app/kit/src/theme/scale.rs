use gpui::{Rems, rems};

use super::{Skin, Theme};

const ROOT: f32 = 16.0;

pub(super) const UI_FONT: &str = ".SystemUIFont";
#[cfg(target_os = "macos")]
pub(super) const MONO_FONT: &str = "Menlo";
#[cfg(not(target_os = "macos"))]
pub(super) const MONO_FONT: &str = "Consolas";

pub const fn unit(pixels: f32) -> Rems {
    rems(pixels / ROOT)
}

impl Theme {
    pub(crate) fn grown(&self, pixels: f32) -> Rems {
        unit(pixels * self.font_scale.max(1.0))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    None,
    Xs,
    S,
    #[default]
    M,
    L,
    Xl,
}

impl Size {
    pub const ALL: [Self; 6] = [Self::None, Self::Xs, Self::S, Self::M, Self::L, Self::Xl];

    const fn pick(self, steps: [f32; 6]) -> f32 {
        steps[self as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Radius {
    Small,
    Medium,
    Large,
    Pill,
}

impl Theme {
    pub fn text_size(&self, size: Size) -> Rems {
        unit(size.pick([13.0, 11.0, 12.0, 13.0, 15.0, 20.0]) * self.font_scale)
    }

    pub fn line_height(&self, size: Size) -> Rems {
        unit(size.pick([19.0, 16.0, 17.0, 19.0, 22.0, 28.0]) * self.font_scale)
    }

    pub fn display_size(&self, size: Size) -> Rems {
        unit(size.pick([28.0, 18.0, 22.0, 28.0, 36.0, 48.0]) * self.font_scale)
    }

    pub fn space(&self, size: Size) -> Rems {
        unit(size.pick([0.0, 4.0, 6.0, 8.0, 12.0, 16.0]))
    }

    pub fn icon_size(&self, size: Size) -> Rems {
        unit(size.pick([16.0, 12.0, 14.0, 16.0, 20.0, 28.0]))
    }

    pub fn control_height(&self, size: Size) -> Rems {
        unit(size.pick([28.0, 22.0, 24.0, 28.0, 32.0, 36.0]) * self.font_scale.max(1.0))
    }

    pub fn around(&self, inner: Radius, gap: Rems) -> Rems {
        self.radius(inner) + gap
    }

    pub fn radius(&self, radius: Radius) -> Rems {
        let onyx = self.skin == Skin::Onyx;
        unit(match radius {
            Radius::Small => 6.0,
            Radius::Medium => if onyx { 10.0 } else { 8.0 },
            Radius::Large => if onyx { 17.0 } else { 12.0 },
            Radius::Pill => 999.0,
        })
    }
}
