use serde::{Deserialize, Serialize};

use crate::number::round_half_up;

pub const ROW_HEIGHT: f64 = 28.0;
pub const COVER_HEIGHT: f64 = 40.0;
pub const USUAL_MAX_HEIGHT: f64 = 300.0;
pub const BUBBLE_HEIGHT: f64 = 38.0;
pub const ROW_GAP: f64 = 6.0;
const PADDING: f64 = 10.0;
const MIN_HEIGHT: f64 = 48.0;

#[derive(Clone, Debug, PartialEq)]
pub struct ColumnRow {
    pub key: String,
    pub height: f64,
    pub grows: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub shown: Vec<ColumnRow>,
    pub hidden: usize,
    pub height: f64,
    pub offsets: Vec<f64>,
}

fn height_of(rows: &[f64]) -> f64 {
    if rows.is_empty() {
        return PADDING * 2.0 + ROW_HEIGHT;
    }
    PADDING * 2.0 + rows.iter().sum::<f64>() + ROW_GAP * (rows.len() - 1) as f64
}

fn offsets_of(rows: &[f64]) -> Vec<f64> {
    let place = |top: &mut f64, height: &f64| {
        let offset = *top;
        *top += height + ROW_GAP;
        Some(offset)
    };
    rows.iter().scan(PADDING, place).collect()
}

pub fn column(rows: &[ColumnRow], most: f64) -> Column {
    let heights: Vec<f64> = rows.iter().map(|row| row.height).collect();
    let laid = |count: usize, heights: &[f64]| Column {
        shown: rows[..count].to_vec(),
        hidden: rows.len() - count,
        height: height_of(heights),
        offsets: offsets_of(heights),
    };
    if height_of(&heights) <= most {
        return laid(rows.len(), &heights);
    }
    let with_more = |count: usize| {
        let mut kept = heights[..count].to_vec();
        kept.push(ROW_HEIGHT);
        kept
    };
    let count = (1..rows.len())
        .rev()
        .find(|&count| height_of(&with_more(count)) <= most)
        .unwrap_or(rows.len().min(1));
    laid(count, &with_more(count))
}

impl Column {
    pub fn filling(mut self, height: f64) -> Self {
        let extra = height - self.height;
        if extra <= 0.0 {
            return self;
        }
        self.height = height;
        let growing = self.shown.iter().position(|row| row.grows);
        if let Some(at) = growing {
            self.shown[at].height += extra;
        }
        let shift = |at: usize| match growing {
            None => (extra / 2.0).floor(),
            Some(growing) if at > growing => extra,
            Some(_) => 0.0,
        };
        for (at, offset) in self.offsets.iter_mut().enumerate() {
            *offset += shift(at);
        }
        self
    }

    pub fn bubble_top(&self, row_center: Option<f64>, radius: f64) -> f64 {
        let center = row_center.unwrap_or(self.height / 2.0);
        let least = radius.min(((self.height - BUBBLE_HEIGHT) / 2.0).max(0.0));
        let most = (self.height - radius - BUBBLE_HEIGHT).max(least);
        round_half_up((center - BUBBLE_HEIGHT / 2.0).clamp(least, most))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ColumnHeight {
    #[default]
    Content,
    Panel,
    Custom(f64),
}

impl ColumnHeight {
    pub fn target(self, panel: f64, panel_scale: f64, bar_scale: f64) -> Option<f64> {
        let shown = match self {
            Self::Content => return None,
            Self::Panel => panel * panel_scale,
            Self::Custom(height) => height,
        };
        (bar_scale > 0.0).then(|| round_half_up(shown / bar_scale).max(MIN_HEIGHT))
    }
}
