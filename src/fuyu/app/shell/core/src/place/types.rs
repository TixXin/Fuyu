use serde::{Deserialize, Serialize};

use super::saved::SavedPosition;
use super::size::{COLLAPSED_HEIGHT, STAGE_HEIGHT};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, width: i32, height: i32) -> Self {
        Self {
            left,
            top,
            width,
            height,
        }
    }

    pub const fn right(self) -> i32 {
        self.left + self.width
    }

    pub const fn bottom(self) -> i32 {
        self.top + self.height
    }

    pub const fn contains(self, (x, y): (i32, i32)) -> bool {
        x >= self.left && x < self.right() && y >= self.top && y < self.bottom()
    }

    pub const fn is_usable(self) -> bool {
        self.width > 0 && self.height > 0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    pub const fn new(left: f64, top: f64, width: f64, height: f64) -> Self {
        Self {
            left,
            top,
            width,
            height,
        }
    }

    pub const fn right(self) -> f64 {
        self.left + self.width
    }

    pub const fn bottom(self) -> f64 {
        self.top + self.height
    }

    pub const fn center(self) -> (f64, f64) {
        (self.left + self.width / 2.0, self.top + self.height / 2.0)
    }

    pub fn contains(self, (x, y): (f64, f64)) -> bool {
        x >= self.left && x <= self.right() && y >= self.top && y <= self.bottom()
    }

    pub(crate) const fn grown(self, margin: f64) -> Self {
        Self {
            left: self.left - margin,
            top: self.top - margin,
            width: self.width + 2.0 * margin,
            height: self.height + 2.0 * margin,
        }
    }

    pub(crate) fn rounded_center(self) -> (i32, i32) {
        let (x, y) = self.center();
        (x.round() as i32, y.round() as i32)
    }
}

impl From<Rect> for Area {
    fn from(rect: Rect) -> Self {
        Self::new(
            f64::from(rect.left),
            f64::from(rect.top),
            f64::from(rect.width),
            f64::from(rect.height),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Edge {
    Top,
    Left,
    Right,
    Bottom,
}

impl Edge {
    pub const fn is_side(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Collapsed,
    Preview,
    Expanded,
}

impl Mode {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "collapsed" => Some(Self::Collapsed),
            "preview" => Some(Self::Preview),
            "expanded" => Some(Self::Expanded),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MonitorFollow {
    #[default]
    Primary,
    Cursor,
    Foreground,
}

impl MonitorFollow {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "primary" => Some(Self::Primary),
            "cursor" => Some(Self::Cursor),
            "foreground" => Some(Self::Foreground),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TuckStyle {
    #[default]
    Edge,
    Line,
    Hidden,
}

impl TuckStyle {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "edge" => Some(Self::Edge),
            "line" => Some(Self::Line),
            "hidden" => Some(Self::Hidden),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CornerShape {
    Round,
    #[default]
    Squircle,
}

impl CornerShape {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "round" => Some(Self::Round),
            "squircle" => Some(Self::Squircle),
            _ => None,
        }
    }

    pub(crate) fn contains(self, dx: f64, dy: f64, radius: f64) -> bool {
        match self {
            Self::Round => dx * dx + dy * dy <= radius * radius,
            Self::Squircle => dx.powi(4) + dy.powi(4) <= radius.powi(4),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ScreenMark {
    pub id: u32,
    pub left: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top: Option<i32>,
    pub width: i32,
    pub scale: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "SavedPosition")]
pub struct Position {
    pub x: i32,
    pub y: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge: Option<Edge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub along: Option<f64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub taskbar: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<ScreenMark>,
}

impl Position {
    pub const fn at(x: i32, y: i32) -> Self {
        Self {
            x,
            y,
            edge: None,
            along: None,
            taskbar: false,
            screen: None,
        }
    }

    pub fn side(self) -> Option<(Edge, f64)> {
        let edge = self.edge.filter(|edge| edge.is_side())?;
        Some((edge, self.along.unwrap_or(0.5).clamp(0.0, 1.0)))
    }

    pub fn is_bottom(self) -> bool {
        self.edge == Some(Edge::Bottom)
    }

    pub(crate) fn is_docked(self) -> bool {
        self.edge.is_some_and(|edge| edge != Edge::Top)
    }

    pub(crate) fn center(self, stage_width: f64, scale: f64) -> (f64, f64) {
        let down = if self.is_bottom() {
            STAGE_HEIGHT - COLLAPSED_HEIGHT / 2.0
        } else {
            COLLAPSED_HEIGHT / 2.0
        };
        (
            f64::from(self.x) + stage_width * scale / 2.0,
            f64::from(self.y) + down * scale,
        )
    }
}
