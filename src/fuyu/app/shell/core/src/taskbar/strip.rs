use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::{Bar, arrange, free, gap, tray_start};
use crate::place::Rect;

pub const LOOK_AGAIN_MS: f64 = 500.0;
pub const LEAVES_AFTER_MS: f64 = 120_000.0;
pub const SLOT_WIDTH_RANGE: RangeInclusive<f64> = 40.0..=480.0;

const LONGEST_KEY: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TaskbarSettings {
    pub off: bool,
    pub picked: Option<String>,
}

impl TaskbarSettings {
    #[must_use]
    pub fn cleaned(mut self) -> Self {
        self.picked = self
            .picked
            .filter(|key| !key.is_empty() && key.len() <= LONGEST_KEY);
        self
    }

    pub fn chosen<'a>(&self, offered: &[&'a str]) -> Option<&'a str> {
        if self.off {
            return None;
        }
        match &self.picked {
            Some(picked) => offered.iter().copied().find(|key| key == picked),
            None => offered.first().copied(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Target {
    #[default]
    Primary,
    All,
    Screen(Rect),
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Want {
    pub width: f64,
    pub screen: Option<Rect>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    Shown,
    BarHidden,
    Covered,
    Upright,
    NoRoom,
    #[default]
    NoBar,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seat {
    pub state: State,
    pub bar: Option<isize>,
    pub at: Option<Rect>,
    pub logical: Option<Rect>,
    pub light: bool,
}

pub fn select_bars(bars: &[Bar], target: Target) -> Vec<&Bar> {
    match target {
        Target::Primary => bars.iter().find(|bar| bar.primary).into_iter().collect(),
        Target::Screen(screen) => bars.iter().find(|bar| bar.screen == screen).into_iter().collect(),
        Target::All => {
            let mut picked: Vec<_> = bars.iter().collect();
            picked.sort_by_key(|bar| (!bar.primary, bar.screen.left, bar.screen.top));
            picked
        }
        Target::Missing => Vec::new(),
    }
}

pub fn seat_on_bar(bar: &Bar, width: f64) -> Seat {
    let size = (width.is_finite() && bar.scale.is_finite() && bar.scale > 0.0).then(|| {
        let width = width.clamp(*SLOT_WIDTH_RANGE.start(), *SLOT_WIDTH_RANGE.end());
        (width * bar.scale).round() as i32
    });
    let gap = gap(bar);
    let span = size
        .filter(|size| *size > 0)
        .and_then(|size| arrange(&free(bar, gap), tray_start(bar), &[size], gap)[0]);
    let state = if bar.is_hidden() {
        State::BarHidden
    } else if bar.covered {
        State::Covered
    } else if !bar.edge().lies_flat() {
        State::Upright
    } else if span.is_none() {
        State::NoRoom
    } else {
        State::Shown
    };
    let at = span
        .filter(|_| state == State::Shown)
        .map(|span| bar.place(span));
    Seat {
        state,
        bar: Some(bar.id),
        at,
        logical: at.map(|frame| crate::popup::logical(frame, bar.scale as f32)),
        light: bar.light,
    }
}

pub fn seat(bars: &[Bar], want: Want) -> Seat {
    let target = match want.screen {
        Some(screen) => Target::Screen(screen),
        None => Target::Primary,
    };
    let Some(bar) = select_bars(bars, target).into_iter().next() else {
        return Seat::default();
    };
    seat_on_bar(bar, want.width)
}
