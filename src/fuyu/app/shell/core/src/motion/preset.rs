use serde::{Deserialize, Serialize};

use super::{
    bounce::Bounce,
    curve::{Curve, EASE_OUT},
    table,
};
use crate::{number::round_half_up, place::SLIDE_DURATION};

pub const MIN_SPEED: f64 = 0.5;
pub const MAX_SPEED: f64 = 2.0;
const CALM_OPEN_MS: f64 = 240.0;
const CALM_CLOSE_MS: f64 = 160.0;
const CALM_FADE_MS: f64 = 160.0;
const CALM_LEAVE_MS: f64 = 120.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Preset {
    #[default]
    Unified,
    Pop,
    Lively,
    Spring,
    Snappy,
    Soft,
    Unfold,
    Smooth,
    Fast,
    Bouncy,
    Still,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Open,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Track {
    pub ms: f64,
    pub delay: f64,
    pub curve: Curve,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    pub width: Track,
    pub height: Track,
    pub radius: Track,
    pub enter_ms: f64,
    pub enter_delay: f64,
    pub leave_ms: f64,
    pub bloom_ms: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MotionSettings {
    pub preset: Preset,
    pub bounce: Bounce,
    pub speed: f64,
    pub reduced: bool,
}

impl Default for MotionSettings {
    fn default() -> Self {
        Self {
            preset: Preset::default(),
            bounce: Bounce::default(),
            speed: 1.0,
            reduced: false,
        }
    }
}

impl Preset {
    pub const ALL: [Self; 11] = [
        Self::Unified,
        Self::Pop,
        Self::Lively,
        Self::Spring,
        Self::Snappy,
        Self::Soft,
        Self::Unfold,
        Self::Smooth,
        Self::Fast,
        Self::Bouncy,
        Self::Still,
    ];

    pub fn from_name(name: &str) -> Self {
        match name {
            "pop" => Self::Pop,
            "lively" => Self::Lively,
            "spring" => Self::Spring,
            "snappy" => Self::Snappy,
            "soft" => Self::Soft,
            "unfold" => Self::Unfold,
            "smooth" => Self::Smooth,
            "fast" => Self::Fast,
            "bouncy" => Self::Bouncy,
            "none" => Self::Still,
            _ => Self::Unified,
        }
    }
}

pub fn clamp_speed(speed: f64) -> f64 {
    if speed.is_finite() {
        speed.clamp(MIN_SPEED, MAX_SPEED)
    } else {
        1.0
    }
}

impl MotionSettings {
    pub fn timing(&self, direction: Direction) -> Timing {
        let timing = table::timing(self.preset, self.bounce, direction);
        if self.reduced {
            timing.calmed(direction)
        } else {
            timing.at_speed(self.speed)
        }
    }

    pub fn slide(&self) -> Timing {
        let ms = SLIDE_DURATION.as_secs_f64() * 1000.0;
        let track = Track {
            ms,
            delay: 0.0,
            curve: EASE_OUT,
        };
        let timing = Timing {
            width: track,
            height: track,
            radius: track,
            enter_ms: ms / 2.0,
            enter_delay: ms / 4.0,
            leave_ms: ms / 4.0,
            bloom_ms: ms,
        };
        if self.reduced {
            timing.calmed(Direction::Close)
        } else {
            timing.at_speed(self.speed)
        }
    }
}

impl Timing {
    fn at_speed(self, speed: f64) -> Self {
        let speed = clamp_speed(speed);
        let ms = |value: f64| round_half_up(value / speed);
        let track = |track: Track| Track {
            ms: ms(track.ms),
            delay: ms(track.delay),
            ..track
        };
        Self {
            width: track(self.width),
            height: track(self.height),
            radius: track(self.radius),
            enter_ms: ms(self.enter_ms),
            enter_delay: ms(self.enter_delay),
            leave_ms: ms(self.leave_ms),
            bloom_ms: ms(self.bloom_ms),
        }
    }

    fn calmed(self, direction: Direction) -> Self {
        let cap = match direction {
            Direction::Open => CALM_OPEN_MS,
            Direction::Close => CALM_CLOSE_MS,
        };
        let track = |track: Track| Track {
            ms: track.ms.min(cap),
            delay: 0.0,
            curve: EASE_OUT,
        };
        let height = track(self.height);
        let (enter_ms, enter_delay) = match direction {
            Direction::Open => {
                let ms = self.enter_ms.min(CALM_FADE_MS);
                (ms, self.enter_delay.min(height.ms - ms).max(0.0))
            }
            Direction::Close => (
                self.enter_ms.min(CALM_LEAVE_MS),
                self.enter_delay.min(round_half_up(height.ms * 0.6)),
            ),
        };
        Self {
            width: track(self.width),
            height,
            radius: track(self.radius),
            enter_ms,
            enter_delay,
            leave_ms: self.leave_ms.min(CALM_LEAVE_MS),
            bloom_ms: self.bloom_ms.min(height.ms),
        }
    }
}
