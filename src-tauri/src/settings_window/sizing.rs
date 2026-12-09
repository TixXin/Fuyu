use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingsLayout {
    #[default]
    Island,
    Classic,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Size {
    pub width: f64,
    pub height: f64,
}

impl Size {
    pub(super) fn is_valid(self) -> bool {
        self.width.is_finite() && self.height.is_finite() && self.width > 0.0 && self.height > 0.0
    }

    pub(super) fn approx_eq(self, other: Self) -> bool {
        (self.width - other.width).abs() <= 2.0 && (self.height - other.height).abs() <= 2.0
    }
}

pub(super) const SCREEN_MARGIN: f64 = 48.0;
pub(super) const DEFAULT_MIN_WIDTH: f64 = 680.0;
pub(super) const DEFAULT_MIN_HEIGHT: f64 = 420.0;

pub(super) const ISLAND_WANTED: Size = Size {
    width: 1120.0,
    height: 760.0,
};

pub(super) const CLASSIC_WANTED: Size = Size {
    width: 980.0,
    height: 720.0,
};

const LEGACY_ISLAND_WANTED: Size = Size {
    width: 1255.0,
    height: 1193.0,
};

const LEGACY_CLASSIC_WANTED: Size = Size {
    width: 1080.0,
    height: 860.0,
};

pub(super) fn wanted_for(layout: SettingsLayout) -> Size {
    match layout {
        SettingsLayout::Island => ISLAND_WANTED,
        SettingsLayout::Classic => CLASSIC_WANTED,
    }
}

pub(super) fn is_legacy_default(size: Size) -> bool {
    size.approx_eq(LEGACY_ISLAND_WANTED) || size.approx_eq(LEGACY_CLASSIC_WANTED)
}

pub(super) fn fit(wanted: Size, min: Size, screen: Size) -> Size {
    let axis =
        |wanted: f64, min: f64, usable: f64| wanted.min(usable - SCREEN_MARGIN * 2.0).max(min);
    Size {
        width: axis(wanted.width, min.width, screen.width),
        height: axis(wanted.height, min.height, screen.height),
    }
}

pub(super) fn clamp_saved(saved: Size, min: Size, screen: Size) -> Size {
    let axis = |saved: f64, min: f64, usable: f64| saved.min(usable).max(min);
    Size {
        width: axis(saved.width, min.width, screen.width),
        height: axis(saved.height, min.height, screen.height),
    }
}
