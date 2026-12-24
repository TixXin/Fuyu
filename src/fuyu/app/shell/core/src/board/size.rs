use serde::{Deserialize, Serialize};

pub const CELL: f64 = 120.0;
pub const GAP: f64 = 8.0;
pub const STEP: f64 = CELL + GAP;
pub const PADDING_X: f64 = 12.0;
pub const PADDING_Y: f64 = 11.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WidgetSize {
    S,
    #[default]
    M,
    L,
    W,
}

pub fn length(cells: usize) -> f64 {
    (cells as f64 * STEP - GAP).max(0.0)
}

impl WidgetSize {
    pub const ALL: [Self; 4] = [Self::S, Self::M, Self::L, Self::W];

    pub fn name(self) -> &'static str {
        match self {
            Self::S => "s",
            Self::M => "m",
            Self::L => "l",
            Self::W => "w",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|size| size.name() == name)
    }

    pub fn columns(self) -> usize {
        match self {
            Self::S => 1,
            Self::M | Self::L => 2,
            Self::W => 4,
        }
    }

    pub fn rows(self) -> usize {
        match self {
            Self::S | Self::M | Self::W => 1,
            Self::L => 2,
        }
    }

    pub fn content(self) -> (f64, f64) {
        (
            length(self.columns()) - 2.0 * PADDING_X,
            length(self.rows()) - 2.0 * PADDING_Y,
        )
    }

    pub fn usual(offered: &[Self]) -> Option<Self> {
        if offered.contains(&Self::M) {
            return Some(Self::M);
        }
        offered.first().copied()
    }

    pub fn next(self, offered: &[Self]) -> Option<Self> {
        let order: Vec<_> = Self::ALL
            .into_iter()
            .filter(|size| offered.contains(size))
            .collect();
        if order.len() < 2 {
            return None;
        }
        let after = order.iter().position(|size| *size == self);
        Some(order[after.map_or(0, |at| (at + 1) % order.len())])
    }
}
