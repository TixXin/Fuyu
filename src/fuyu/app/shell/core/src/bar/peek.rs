use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub const ROTATE_MS: f64 = 4_000.0;
pub const DRAWER: f64 = 52.0;
pub const LEAST_BAR: f64 = 38.0;
pub const PAGE_WIDTH: f64 = 456.0;
pub const PAGE_SIDE: f64 = 12.0;
pub const PAGE_TOP: f64 = 4.0;
pub const PAGE_DOTS: f64 = 16.0;
pub const MOST_ROWS: u8 = 2;
const PAGE_HEIGHTS: [f64; MOST_ROWS as usize] = [104.0, 214.0];
const LEAST_WIDTH: f64 = 400.0;
const LEAST_WIDTH_OF_TWO: f64 = 468.0;
const WIDER: f64 = 40.0;
pub const MAX_WIDER: u16 = 600;
pub const MAX_TALLER: u16 = 60;
const ENTRIES_MAX: usize = 64;
const SECOND_MS: i64 = 1_000;
const MINUTE_MS: i64 = 60 * SECOND_MS;
const DAY_MS: i64 = 86_400 * SECOND_MS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PeekLayout {
    #[default]
    Single,
    Dual,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WhenEmpty {
    Summary,
    #[default]
    Clock,
    Hide,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PeekSettings {
    pub order: Vec<String>,
    pub hidden: Vec<String>,
    pub empty: WhenEmpty,
    pub layout: PeekLayout,
    pub rotates: bool,
    pub follows_item: bool,
    pub wider: u16,
    pub taller: u16,
    pub rows: u8,
}

impl Default for PeekSettings {
    fn default() -> Self {
        Self {
            order: Vec::new(),
            hidden: Vec::new(),
            empty: WhenEmpty::default(),
            layout: PeekLayout::default(),
            rotates: true,
            follows_item: true,
            wider: 0,
            taller: 0,
            rows: 1,
        }
    }
}

fn distinct(ids: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    ids.into_iter()
        .filter(|id| !id.is_empty() && seen.insert(id.clone()))
        .take(ENTRIES_MAX)
        .collect()
}

impl PeekSettings {
    pub fn cleaned(self) -> Self {
        Self {
            order: distinct(self.order),
            hidden: distinct(self.hidden),
            wider: self.wider.min(MAX_WIDER),
            taller: self.taller.min(MAX_TALLER),
            rows: self.rows.clamp(1, MOST_ROWS),
            ..self
        }
    }

    pub fn page_height(&self) -> f64 {
        PAGE_HEIGHTS[usize::from(self.rows.clamp(1, MOST_ROWS)) - 1]
    }

    pub fn paged_drawer(&self) -> f64 {
        PAGE_TOP + self.page_height() + PAGE_DOTS
    }

    pub fn paged_size(&self, bar_width: f64, bar_height: f64, panel: f64) -> (f64, f64) {
        let (wide, _) = self.size(bar_width, bar_height, panel);
        (wide.max(PAGE_WIDTH), bar_height.max(LEAST_BAR) + self.paged_drawer())
    }

    pub fn columns(&self) -> usize {
        match self.layout {
            PeekLayout::Single => 1,
            PeekLayout::Dual => 2,
        }
    }

    pub fn drawer(&self) -> f64 {
        DRAWER + f64::from(self.taller.min(MAX_TALLER))
    }

    pub fn size(&self, bar_width: f64, bar_height: f64, panel: f64) -> (f64, f64) {
        let usual = width(bar_width, panel, self.layout);
        let most = panel.max(bar_width).max(usual);
        let wide = (usual + f64::from(self.wider.min(MAX_WIDER))).min(most);
        (wide, height(bar_height) - DRAWER + self.drawer())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DayClock {
    pub month: u32,
    pub day: u32,
    pub weekday: usize,
    pub hour: u32,
    pub minute: u32,
    pub next_minute_ms: f64,
}

pub fn day_clock(utc_ms: f64, utc_offset_sec: i32) -> DayClock {
    let utc = if utc_ms.is_finite() {
        utc_ms.floor() as i64
    } else {
        0
    };
    let offset_ms = i64::from(utc_offset_sec) * SECOND_MS;
    let local_ms = utc.saturating_add(offset_ms);
    let days = local_ms.div_euclid(DAY_MS);
    let in_day_ms = local_ms.rem_euclid(DAY_MS);
    let minute_of_day = in_day_ms / MINUTE_MS;
    let hour = (minute_of_day / 60) as u32;
    let minute = (minute_of_day % 60) as u32;
    let weekday = (days + 3).rem_euclid(7) as usize;
    let shifted = days + 719_468;
    let day_of_era = shifted.rem_euclid(146_097) as u32;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let into_minute = local_ms.rem_euclid(MINUTE_MS);
    let next_minute_ms = (utc + (MINUTE_MS - into_minute)) as f64;
    DayClock {
        month,
        day,
        weekday,
        hour,
        minute,
        next_minute_ms,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Peek {
    pub plugin: String,
    pub urgent: bool,
    pub lead: bool,
    pub items: Vec<String>,
}

pub fn ordered<'a>(cards: &'a [Peek], settings: &PeekSettings) -> Vec<&'a Peek> {
    let mut kept: Vec<&Peek> = Vec::new();
    for card in cards {
        let seen = kept.iter().any(|other| other.plugin == card.plugin);
        if !seen && !settings.hidden.contains(&card.plugin) {
            kept.push(card);
        }
    }
    let rank = |card: &Peek| {
        let place = settings.order.iter().position(|name| *name == card.plugin);
        (!card.urgent, !card.lead, place.unwrap_or(settings.order.len()))
    };
    kept.sort_by_key(|card| rank(card));
    kept
}

pub fn shown<'a>(ordered: &[&'a Peek], settings: &PeekSettings, together: usize, since_ms: f64) -> Vec<&'a Peek> {
    let together = together.max(1);
    let urgent = ordered.first().is_some_and(|card| card.urgent);
    let turns = ordered.len().div_ceil(together).max(1);
    let turn = if urgent || !settings.rotates {
        0
    } else {
        (since_ms.max(0.0) / ROTATE_MS) as usize % turns
    };
    let from = turn * together;
    ordered.iter().skip(from).take(together).copied().collect()
}

pub fn for_item<'a>(cards: &'a [Peek], item: &str, settings: &PeekSettings) -> Option<&'a Peek> {
    let about = |card: &&Peek| card.items.iter().any(|name| name == item);
    cards
        .iter()
        .filter(|card| settings.follows_item && !settings.hidden.contains(&card.plugin))
        .find(about)
}

pub fn height(bar: f64) -> f64 {
    bar.max(LEAST_BAR) + DRAWER
}

pub fn width(bar: f64, panel: f64, layout: PeekLayout) -> f64 {
    let least = match layout {
        PeekLayout::Single => LEAST_WIDTH,
        PeekLayout::Dual => LEAST_WIDTH_OF_TWO,
    };
    let most = panel.max(bar).max(least);
    (bar + WIDER).max(least).min(most)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pages {
    own: usize,
    at: usize,
    last: usize,
}

impl Pages {
    pub fn is_paged(&self) -> bool {
        self.own > 0
    }

    pub fn count(&self) -> usize {
        self.own + 1
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn set(&mut self, own: usize) -> bool {
        let before = *self;
        self.own = own;
        self.at = self.at.min(own);
        self.last = self.last.min(own);
        before != *self
    }

    pub fn open(&mut self, something_waits: bool) {
        self.at = if something_waits || self.own == 0 { 0 } else { self.last.max(1) };
    }

    pub fn turn(&mut self, to: usize) -> bool {
        if to > self.own || to == self.at {
            return false;
        }
        self.at = to;
        self.last = to;
        true
    }

    pub fn step(&mut self, forward: bool) -> bool {
        let to = if forward { self.at + 1 } else { self.at.wrapping_sub(1) };
        self.turn(to)
    }
}
