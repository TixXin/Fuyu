use serde::{Deserialize, Serialize};

use super::{NARROWEST, SHORTEST, STEP, TALLEST, WIDEST};

const ALMOST: f64 = 0.5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Frame {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Canvas {
    pub width: f64,
    pub height: f64,
}

impl Canvas {
    pub(super) fn is_good(self) -> bool {
        self.width.is_finite() && self.width > 0.0 && self.height.is_finite() && self.height > 0.0
    }
}

pub(super) fn grid(value: f64) -> f64 {
    (value / STEP).round() * STEP
}

impl Frame {
    pub const fn new(left: f64, top: f64, width: f64, height: f64) -> Self {
        Self {
            left,
            top,
            width,
            height,
        }
    }

    pub fn right(&self) -> f64 {
        self.left + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.top + self.height
    }

    pub fn at(self, left: f64, top: f64) -> Self {
        Self { left, top, ..self }
    }

    pub fn is_good(&self) -> bool {
        [self.left, self.top, self.width, self.height]
            .iter()
            .all(|value| value.is_finite())
            && self.width > 0.0
            && self.height > 0.0
    }

    pub fn sized(self) -> Self {
        Self {
            width: grid(self.width).clamp(NARROWEST, WIDEST),
            height: grid(self.height).clamp(SHORTEST, TALLEST),
            ..self
        }
    }

    pub fn meets(&self, other: &Self, gap: f64) -> bool {
        self.left < other.right() + gap - ALMOST
            && other.left < self.right() + gap - ALMOST
            && self.top < other.bottom() + gap - ALMOST
            && other.top < self.bottom() + gap - ALMOST
    }

    pub(super) fn overlap(&self, other: &Self) -> f64 {
        let width = self.right().min(other.right()) - self.left.max(other.left);
        let height = self.bottom().min(other.bottom()) - self.top.max(other.top);
        width.max(0.0) * height.max(0.0)
    }
}
