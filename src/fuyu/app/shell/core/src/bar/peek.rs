use serde::{Deserialize, Serialize};

pub const ROTATE_MS: f64 = 4_000.0;
pub const LEAVE_MS: f64 = 220.0;
const DRAWER: f64 = 52.0;
const LEAST_BAR: f64 = 38.0;
const LEAST_WIDTH: f64 = 400.0;
const LEAST_WIDTH_OF_TWO: f64 = 468.0;
const WIDER: f64 = 40.0;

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
    #[default]
    Summary,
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
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Peek {
    pub plugin: String,
    pub urgent: bool,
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
        (!card.urgent, place.unwrap_or(settings.order.len()))
    };
    kept.sort_by_key(|card| rank(card));
    kept
}

pub fn shown<'a>(ordered: &[&'a Peek], settings: &PeekSettings, since_ms: f64) -> Vec<&'a Peek> {
    let together = match settings.layout {
        PeekLayout::Single => 1,
        PeekLayout::Dual => 2,
    };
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
