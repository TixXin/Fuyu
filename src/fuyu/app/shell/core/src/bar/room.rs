use serde::{Deserialize, Serialize};

use crate::number::{positive, round_half_up};

pub const STAGE_WIDTH: f64 = 820.0;
pub const MAX_TOP_FILLET: f64 = 12.0;
pub const MIN_TEXT_WIDTH: f64 = 280.0;
pub const MAX_TEXT_WIDTH: f64 = 340.0;
pub const MAX_FITTED_WIDTH: f64 = 520.0;
pub const MIN_FIXED_WIDTH: f64 = 220.0;
pub const MIN_STRIP_PERCENT: f64 = 50.0;
pub const MAX_STRIP_PERCENT: f64 = 100.0;
pub const AUTO_WING_MAX: f64 = 170.0;
pub const DEFAULT_NOTCH_WIDTH: f64 = 240.0;
pub const MIN_BAR_HEIGHT: f64 = 28.0;
pub const BAR_HEIGHT: f64 = 38.0;
pub const MAX_GROWN_BAR_HEIGHT: f64 = 140.0;
pub const MIN_EXPANDED_WIDTH: f64 = 560.0;
pub const MIN_EXPANDED_HEIGHT: f64 = 710.0;
const STAGE_PADDING_Y: f64 = 24.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WidthMode {
    #[default]
    Auto,
    Fixed,
    Strip,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarRoom {
    pub scale: f64,
    pub width_extra: f64,
    pub on_taskbar: bool,
    pub screen_width: f64,
}

impl Default for BarRoom {
    fn default() -> Self {
        Self {
            scale: 1.0,
            width_extra: 0.0,
            on_taskbar: false,
            screen_width: STAGE_WIDTH,
        }
    }
}

pub fn max_island_width(scale: f64, screen_width: f64) -> f64 {
    let scale = positive(Some(scale), 1.0);
    ((screen_width.max(STAGE_WIDTH) - 4.0) / scale).floor() - 2.0 * MAX_TOP_FILLET
}

pub fn max_expanded_width(scale: f64, screen_width: f64) -> f64 {
    max_island_width(scale, screen_width).max(MIN_EXPANDED_WIDTH)
}

pub fn max_expanded_height(scale: f64, screen_height: f64) -> f64 {
    let scale = positive(Some(scale), 1.0);
    ((screen_height - STAGE_PADDING_Y) / scale)
        .floor()
        .max(MIN_EXPANDED_HEIGHT)
}

impl BarRoom {
    pub fn max_bar_width(&self) -> f64 {
        if self.on_taskbar {
            max_island_width(self.scale, STAGE_WIDTH).min(MAX_FITTED_WIDTH)
        } else {
            max_island_width(self.scale, self.screen_width)
        }
    }

    pub fn cap(&self, mode: WidthMode) -> f64 {
        let widest = self.max_bar_width();
        if mode != WidthMode::Auto {
            return widest;
        }
        (MAX_TEXT_WIDTH + round_half_up(self.width_extra))
            .max(MAX_FITTED_WIDTH)
            .min(widest)
    }

    pub fn max_width_extra(&self) -> f64 {
        self.max_bar_width() - MAX_TEXT_WIDTH
    }

    pub fn max_wing_width(&self, notch_width: f64) -> f64 {
        let scale = positive(Some(self.scale), 1.0);
        let gap = (notch_width / scale).ceil();
        let available = ((max_island_width(scale, self.screen_width) - gap) / 2.0).floor();
        available.max(AUTO_WING_MAX)
    }
}

pub fn grown_bar_height(height: f64, fallback: f64) -> f64 {
    let fit = |value: f64| value.ceil().clamp(MIN_BAR_HEIGHT, MAX_GROWN_BAR_HEIGHT);
    if height.is_finite() {
        fit(height)
    } else if fallback.is_finite() {
        fit(fallback)
    } else {
        BAR_HEIGHT
    }
}
