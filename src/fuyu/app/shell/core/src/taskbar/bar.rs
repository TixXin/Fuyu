use super::Span;
use crate::place::Rect;

const HIDDEN_THICKNESS: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Bottom,
    Top,
    Left,
    Right,
}

impl Edge {
    pub const fn lies_flat(self) -> bool {
        matches!(self, Self::Bottom | Self::Top)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Tray(Rect),
    Obstacle(Rect),
}

impl Part {
    pub const fn area(self) -> Rect {
        match self {
            Self::Tray(area) | Self::Obstacle(area) => area,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub id: isize,
    pub area: Rect,
    pub screen: Rect,
    pub scale: f64,
    pub primary: bool,
    pub covered: bool,
    pub light: bool,
    pub parts: Option<Vec<Part>>,
}

impl Bar {
    pub const fn edge(&self) -> Edge {
        let (area, screen) = (self.area, self.screen);
        if area.width >= area.height {
            if area.top - screen.top < screen.bottom() - area.bottom() {
                Edge::Top
            } else {
                Edge::Bottom
            }
        } else if area.left - screen.left < screen.right() - area.right() {
            Edge::Left
        } else {
            Edge::Right
        }
    }

    pub fn is_hidden(&self) -> bool {
        let (area, screen) = (self.area, self.screen);
        let seen = if self.edge().lies_flat() {
            area.bottom().min(screen.bottom()) - area.top.max(screen.top)
        } else {
            area.right().min(screen.right()) - area.left.max(screen.left)
        };
        seen < HIDDEN_THICKNESS
    }

    pub fn thickness(&self) -> i32 {
        self.area.width.min(self.area.height)
    }

    pub(super) fn along(&self, area: Rect) -> Span {
        if self.edge().lies_flat() {
            Span::new(area.left, area.right())
        } else {
            Span::new(area.top, area.bottom())
        }
    }

    pub(super) fn place(&self, span: Span) -> Rect {
        let area = self.area;
        if self.edge().lies_flat() {
            Rect::new(span.start, area.top, span.length(), area.height)
        } else {
            Rect::new(area.left, span.start, area.width, span.length())
        }
    }
}
