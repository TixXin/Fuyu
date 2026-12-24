use serde::{Deserialize, de::IgnoredAny};

use super::size::{COLLAPSED_HEIGHT, STAGE_HEIGHT};
use super::types::{Edge, Position, ScreenMark};

const FROM_THE_SIDE: f64 = 240.0;

#[derive(Deserialize)]
#[serde(untagged)]
enum Heard<T> {
    Right(T),
    Wrong(IgnoredAny),
}

impl<T> Default for Heard<T> {
    fn default() -> Self {
        Self::Wrong(IgnoredAny)
    }
}

impl<T> Heard<T> {
    fn right(self) -> Option<T> {
        match self {
            Self::Right(value) => Some(value),
            Self::Wrong(_) => None,
        }
    }
}

#[derive(Deserialize)]
struct SavedMark {
    id: u32,
    left: i32,
    top: Option<i32>,
    width: i32,
    scale: f64,
}

#[derive(Deserialize)]
pub(crate) struct SavedPosition {
    x: f64,
    y: f64,
    #[serde(default)]
    edge: Heard<Edge>,
    #[serde(default)]
    along: Heard<f64>,
    #[serde(default)]
    taskbar: Heard<bool>,
    #[serde(default)]
    screen: Heard<SavedMark>,
}

impl SavedMark {
    fn cleaned(self) -> Option<ScreenMark> {
        let fits = self.width > 0 && self.scale.is_finite() && self.scale > 0.0;
        fits.then_some(ScreenMark {
            id: self.id,
            left: self.left,
            top: self.top,
            width: self.width,
            scale: self.scale,
        })
    }
}

impl From<SavedPosition> for Position {
    fn from(saved: SavedPosition) -> Self {
        let edge = saved.edge.right();
        let along = saved.along.right();
        Self {
            x: saved.x.round() as i32,
            y: saved.y.round() as i32,
            edge,
            along: along.filter(|along| (0.0..=1.0).contains(along)),
            taskbar: edge == Some(Edge::Bottom) && saved.taskbar.right() == Some(true),
            screen: saved.screen.right().and_then(SavedMark::cleaned),
        }
    }
}

impl Position {
    pub fn floating(self) -> Self {
        let scale = self.screen.map_or(1.0, |mark| mark.scale);
        let by = |length: f64| (length * scale).round() as i32;
        let (across, down) = match self.edge {
            Some(Edge::Left) => (-by(FROM_THE_SIDE), 0),
            Some(Edge::Right) => (by(FROM_THE_SIDE), 0),
            Some(Edge::Bottom) => (0, by(STAGE_HEIGHT - COLLAPSED_HEIGHT)),
            Some(Edge::Top) | None => return self,
        };
        Self {
            screen: self.screen,
            ..Self::at(self.x + across, self.y + down)
        }
    }
}
