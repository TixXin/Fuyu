use serde::{Deserialize, Serialize};

use super::{
    bounce::Bounce,
    curve::{Curve, EASE_OUT},
    lengths::{Calm, Lengths},
    pace::{Bend, Pace},
    table,
};
use crate::number::round_half_up;

pub const MIN_SPEED: f64 = 0.25;
pub const MAX_SPEED: f64 = 3.0;
const USUAL_SPEED: f64 = 1.5;
const USUAL_CLOSE_SPEED: f64 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Preset {
    Unified,
    Pop,
    Lively,
    #[default]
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
    pub close_speed: f64,
    pub open_pace: Pace,
    pub open_bend: Bend,
    pub close_pace: Pace,
    pub close_bend: Bend,
    pub reduced: bool,
}

impl Default for MotionSettings {
    fn default() -> Self {
        Self {
            preset: Preset::default(),
            bounce: Bounce::default(),
            speed: USUAL_SPEED,
            close_speed: USUAL_CLOSE_SPEED,
            open_pace: Pace::default(),
            open_bend: Bend::default(),
            close_pace: Pace::default(),
            close_bend: Bend::default(),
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
    pub fn timing(&self, direction: Direction, lengths: &Lengths, calm: &Calm) -> Timing {
        let timing = table::timing(self.preset, self.bounce, direction, lengths);
        if self.reduced {
            timing.calmed(direction, calm)
        } else {
            let (speed, curve) = match direction {
                Direction::Open => (self.speed, self.open_pace.curve(self.open_bend)),
                Direction::Close => (self.close_speed, self.close_pace.curve(self.close_bend)),
            };
            timing.bent(curve).at_speed(speed)
        }
    }

    pub fn slide(&self, ms: f64, calm: &Calm) -> Timing {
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
            timing.calmed(Direction::Close, calm)
        } else {
            timing.at_speed(self.speed)
        }
    }
}

impl Timing {
    fn bent(self, curve: Option<Curve>) -> Self {
        let Some(curve) = curve else { return self };
        let track = |track: Track| Track { curve, ..track };
        Self {
            width: track(self.width),
            height: track(self.height),
            radius: track(self.radius),
            ..self
        }
    }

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

    fn calmed(self, direction: Direction, calm: &Calm) -> Self {
        let cap = match direction {
            Direction::Open => calm.open_ms,
            Direction::Close => calm.close_ms,
        };
        let track = |track: Track| Track {
            ms: track.ms.min(cap),
            delay: 0.0,
            curve: EASE_OUT,
        };
        let height = track(self.height);
        let (enter_ms, enter_delay) = match direction {
            Direction::Open => {
                let ms = self.enter_ms.min(calm.enter_ms);
                (ms, self.enter_delay.min(height.ms - ms).max(0.0))
            }
            Direction::Close => (
                self.enter_ms.min(calm.leave_ms),
                self.enter_delay.min(round_half_up(height.ms * 0.6)),
            ),
        };
        Self {
            width: track(self.width),
            height,
            radius: track(self.radius),
            enter_ms,
            enter_delay,
            leave_ms: self.leave_ms.min(calm.leave_ms),
            bloom_ms: self.bloom_ms.min(height.ms),
        }
    }
}
