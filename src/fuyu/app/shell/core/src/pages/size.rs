use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::number::round_half_up;

pub const MIN_WIDTH: f64 = 480.0;
pub const MAX_WIDTH: f64 = 7680.0;
pub const MIN_HEIGHT: f64 = 240.0;
pub const MAX_HEIGHT: f64 = 4320.0;
pub const BASE_HEIGHT: f64 = 320.0;
const PAGES_MAX: usize = 64;
const ID_MAX: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PanelSize {
    pub width: f64,
    pub height: f64,
}

impl PanelSize {
    pub fn clamped(self) -> Option<Self> {
        (self.width.is_finite() && self.height.is_finite()).then(|| Self {
            width: round_half_up(self.width).clamp(MIN_WIDTH, MAX_WIDTH),
            height: round_half_up(self.height).clamp(MIN_HEIGHT, MAX_HEIGHT),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSizes<'a> {
    pub panel: PanelSize,
    pub own: &'a BTreeMap<String, PanelSize>,
    pub shared_with: Option<&'a str>,
}

impl PageSizes<'_> {
    pub fn by_default(&self, declared_height: Option<f64>) -> PanelSize {
        let height = match declared_height {
            Some(declared) if declared != BASE_HEIGHT => {
                (self.panel.height + declared - BASE_HEIGHT).clamp(MIN_HEIGHT, MAX_HEIGHT)
            }
            _ => self.panel.height,
        };
        PanelSize {
            height,
            ..self.panel
        }
    }

    pub fn key<'b>(&'b self, page: &'b str) -> &'b str {
        self.shared_with.unwrap_or(page)
    }

    pub fn of(&self, page: &str, declared_height: Option<f64>) -> PanelSize {
        let declared = declared_height.filter(|_| self.shared_with.is_none_or(|home| home == page));
        self.own
            .get(self.key(page))
            .copied()
            .unwrap_or_else(|| self.by_default(declared))
    }

    pub fn widest(&self) -> f64 {
        match self.shared_with {
            Some(home) => self.of(home, None).width,
            None => self
                .own
                .values()
                .map(|size| size.width)
                .fold(self.panel.width, f64::max),
        }
    }
}

pub fn clean(sizes: BTreeMap<String, PanelSize>) -> BTreeMap<String, PanelSize> {
    sizes
        .into_iter()
        .filter(|(page, _)| !page.is_empty() && page.chars().count() <= ID_MAX)
        .filter_map(|(page, size)| Some((page, size.clamped()?)))
        .take(PAGES_MAX)
        .collect()
}
