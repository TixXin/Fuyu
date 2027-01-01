use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer, Serialize, de::IgnoredAny};

use super::size::WidgetSize;

pub const ITEMS_MOST: usize = 48;
const SETTINGS_MOST: usize = 64;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Setting {
    Flag(bool),
    Number(f64),
    Text(String),
}

pub type Settings = BTreeMap<String, Setting>;

pub(crate) fn zero(revision: &u64) -> bool {
    *revision == 0
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    #[serde(default)]
    pub id: String,
    pub plugin: String,
    pub widget: String,
    pub size: WidgetSize,
    #[serde(default, skip_serializing_if = "is_off")]
    pub new_page: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: Settings,
    #[serde(default, skip_serializing_if = "zero")]
    pub revision: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    #[serde(deserialize_with = "readable")]
    pub items: Vec<Item>,
    pub made: u64,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum Maybe<Value> {
    Good(Value),
    Bad(IgnoredAny),
}

impl<Value> Maybe<Value> {
    pub(crate) fn good(self) -> Option<Value> {
        match self {
            Self::Good(value) => Some(value),
            Self::Bad(_) => None,
        }
    }
}

fn is_off(flag: &bool) -> bool {
    !flag
}

fn readable<'de, Source: Deserializer<'de>>(source: Source) -> Result<Vec<Item>, Source::Error> {
    let found = Vec::<Maybe<Item>>::deserialize(source)?;
    Ok(found.into_iter().filter_map(Maybe::good).collect())
}

fn number(id: &str) -> Option<u64> {
    id.parse().ok()
}

impl Layout {
    pub fn cleaned(mut self) -> Self {
        self.items
            .retain(|item| !item.plugin.is_empty() && !item.widget.is_empty());
        self.items.truncate(ITEMS_MOST);
        let known = self.items.iter().filter_map(|item| number(&item.id));
        self.made = known
            .filter(|number| *number < u64::MAX - ITEMS_MOST as u64)
            .fold(self.made.min(u64::MAX / 2), u64::max);
        let mut seen = BTreeSet::new();
        for item in &mut self.items {
            if item.id.is_empty() || !seen.insert(item.id.clone()) {
                self.made += 1;
                item.id = self.made.to_string();
                seen.insert(item.id.clone());
            }
            item.settings = std::mem::take(&mut item.settings)
                .into_iter()
                .filter(|(name, value)| {
                    let is_broken = matches!(value, Setting::Number(number) if !number.is_finite());
                    !name.is_empty() && !is_broken
                })
                .take(SETTINGS_MOST)
                .collect();
        }
        self.clear_stray_page();
        self
    }

    pub fn filled<'a>(
        wanted: impl IntoIterator<Item = (&'a str, &'a str, WidgetSize)>,
        offered: impl Fn(&str, &str) -> Option<Vec<WidgetSize>>,
    ) -> Self {
        let mut made = Self::default();
        for (plugin, widget, size) in wanted {
            let sizes = offered(plugin, widget).unwrap_or_default();
            let size = if sizes.contains(&size) {
                Some(size)
            } else {
                WidgetSize::usual(&sizes)
            };
            if let Some(size) = size {
                made.add(plugin, widget, size);
            }
        }
        made
    }

    pub fn within_rows(mut self, rows: usize) -> Self {
        for item in self.items.iter_mut().filter(|item| item.size.rows() > rows) {
            item.size = WidgetSize::M;
        }
        self
    }

    pub fn is_full(&self) -> bool {
        self.items.len() >= ITEMS_MOST
    }

    pub fn index(&self, id: &str) -> Option<usize> {
        self.items.iter().position(|item| item.id == id)
    }

    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    pub fn make(&mut self, plugin: &str, widget: &str, size: WidgetSize) -> Option<Item> {
        if self.is_full() || plugin.is_empty() || widget.is_empty() {
            return None;
        }
        self.made += 1;
        while self.index(&self.made.to_string()).is_some() {
            self.made += 1;
        }
        Some(Item {
            id: self.made.to_string(),
            plugin: plugin.to_owned(),
            widget: widget.to_owned(),
            size,
            ..Item::default()
        })
    }

    pub fn add(&mut self, plugin: &str, widget: &str, size: WidgetSize) -> Option<String> {
        let item = self.make(plugin, widget, size)?;
        let id = item.id.clone();
        self.items.push(item);
        Some(id)
    }

    pub fn remove(&mut self, id: &str) -> Option<Item> {
        let at = self.index(id)?;
        let item = self.items.remove(at);
        self.clear_stray_page();
        Some(item)
    }

    pub fn resize(&mut self, id: &str, size: WidgetSize) -> bool {
        let Some(at) = self.index(id).filter(|at| self.items[*at].size != size) else {
            return false;
        };
        self.items[at].size = size;
        true
    }

    pub fn set_settings(&mut self, id: &str, settings: Settings) -> bool {
        let Some(at) = self.index(id) else {
            return false;
        };
        let has_changed = self.items[at].settings != settings;
        self.items[at].settings = settings;
        has_changed
    }

    pub fn clear_stray_page(&mut self) {
        if let Some(first) = self.items.first_mut() {
            first.new_page = false;
        }
    }
}
