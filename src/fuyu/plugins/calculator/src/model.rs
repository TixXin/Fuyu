use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const PLUGIN_ID: &str = "@fuyu/calculator";
pub const PAGE: &str = "main";
pub const MAX_HISTORY: usize = 8;
pub const MAX_FIELDS: usize = 120;
pub const MAX_KEY_CHARS: usize = 40;
pub const MAX_VALUE_CHARS: usize = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tab {
    #[default]
    Calc,
    Currency,
    Length,
    Area,
    Volume,
    Weight,
    Temperature,
    Speed,
    Time,
    Date,
    Tax,
    Loan,
    Upper,
    Radix,
    Kinship,
    Bmi,
    Data,
    Angle,
    Pressure,
    Energy,
    Power,
}

pub const TABS: [Tab; 21] = [
    Tab::Calc,
    Tab::Currency,
    Tab::Length,
    Tab::Area,
    Tab::Volume,
    Tab::Weight,
    Tab::Temperature,
    Tab::Speed,
    Tab::Time,
    Tab::Date,
    Tab::Tax,
    Tab::Loan,
    Tab::Upper,
    Tab::Radix,
    Tab::Kinship,
    Tab::Bmi,
    Tab::Data,
    Tab::Angle,
    Tab::Pressure,
    Tab::Energy,
    Tab::Power,
];

impl Tab {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Calc => "calc",
            Self::Currency => "currency",
            Self::Length => "length",
            Self::Area => "area",
            Self::Volume => "volume",
            Self::Weight => "weight",
            Self::Temperature => "temperature",
            Self::Speed => "speed",
            Self::Time => "time",
            Self::Date => "date",
            Self::Tax => "tax",
            Self::Loan => "loan",
            Self::Upper => "upper",
            Self::Radix => "radix",
            Self::Kinship => "kinship",
            Self::Bmi => "bmi",
            Self::Data => "data",
            Self::Angle => "angle",
            Self::Pressure => "pressure",
            Self::Energy => "energy",
            Self::Power => "power",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        TABS.into_iter().find(|tab| tab.id() == id)
    }

    pub fn text_key(self) -> String {
        format!("tabs.{}", self.id())
    }

    pub fn nav_key(self) -> String {
        format!("nav.{}", self.id())
    }
}

pub fn visible_tabs(hidden: &[String]) -> Vec<Tab> {
    let shown: Vec<Tab> = TABS
        .into_iter()
        .filter(|tab| !hidden.iter().any(|item| item == tab.id()))
        .collect();
    if shown.is_empty() { TABS.to_vec() } else { shown }
}

pub fn shown_tab(tab: Tab, hidden: &[String]) -> Tab {
    let visible = visible_tabs(hidden);
    if visible.contains(&tab) {
        tab
    } else {
        visible.first().copied().unwrap_or(Tab::Calc)
    }
}

pub fn opening_tab(last: Tab, open_on: &str, hidden: &[String]) -> Tab {
    let target = Tab::from_id(open_on).unwrap_or(last);
    shown_tab(target, hidden)
}

pub fn cut_chars(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

pub fn history_expr(entry: &str) -> &str {
    match entry.rfind(" = ") {
        Some(at) => &entry[..at],
        None => entry,
    }
}

pub fn push_history(history: &mut Vec<String>, entry: &str) {
    let trimmed = entry.trim();
    if trimmed.is_empty() {
        return;
    }
    let clipped = cut_chars(trimmed, MAX_VALUE_CHARS);
    history.retain(|item| item != &clipped);
    history.insert(0, clipped);
    history.truncate(MAX_HISTORY);
}

pub fn put_field(fields: &mut BTreeMap<String, String>, key: &str, value: &str) {
    if key.is_empty() || key.chars().count() > MAX_KEY_CHARS {
        return;
    }
    if !fields.contains_key(key)
        && fields.len() >= MAX_FIELDS
        && let Some(first) = fields.keys().next().cloned()
    {
        fields.remove(&first);
    }
    fields.insert(key.to_owned(), cut_chars(value, MAX_VALUE_CHARS));
}
