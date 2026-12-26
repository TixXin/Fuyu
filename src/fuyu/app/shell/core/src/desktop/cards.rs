use std::collections::BTreeSet;

use serde::{Deserialize, Deserializer, Serialize};

use super::{MOST, frame::Frame, ground::Home};
use crate::board::layout::{Maybe, Settings, zero};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Card {
    #[serde(default)]
    pub id: String,
    pub plugin: String,
    pub widget: String,
    #[serde(default)]
    pub home: Home,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub settings: Settings,
    #[serde(default, skip_serializing_if = "zero")]
    pub revision: u64,
    #[serde(flatten)]
    pub frame: Frame,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cards {
    #[serde(deserialize_with = "readable")]
    pub items: Vec<Card>,
    pub made: u64,
}

fn readable<'de, Source: Deserializer<'de>>(source: Source) -> Result<Vec<Card>, Source::Error> {
    let found = Vec::<Maybe<Card>>::deserialize(source)?;
    Ok(found.into_iter().filter_map(Maybe::good).collect())
}

impl Cards {
    pub fn cleaned(mut self) -> Self {
        self.items
            .retain(|card| !card.plugin.is_empty() && !card.widget.is_empty());
        self.items.truncate(MOST);
        self.made = self.made.min(u64::MAX / 2);
        let known = self.items.iter().filter_map(|card| card.id.parse().ok());
        self.made = known
            .filter(|number| *number < u64::MAX / 2)
            .fold(self.made, u64::max);
        let mut seen = BTreeSet::new();
        for card in &mut self.items {
            card.frame = if card.frame.is_good() {
                card.frame.sized()
            } else {
                Frame::default()
            };
            if card.id.is_empty() || !seen.insert(card.id.clone()) {
                self.made += 1;
                card.id = self.made.to_string();
                seen.insert(card.id.clone());
            }
        }
        self
    }

    pub fn get(&self, id: &str) -> Option<&Card> {
        self.items.iter().find(|card| card.id == id)
    }

    pub fn has(&self, plugin: &str, widget: &str) -> bool {
        let is_it = |card: &Card| card.plugin == plugin && card.widget == widget;
        self.items.iter().any(is_it)
    }

    pub fn is_full(&self) -> bool {
        self.items.len() >= MOST
    }

    pub fn add(&mut self, plugin: &str, widget: &str, home: Home, frame: Frame) -> Option<String> {
        if plugin.is_empty() || widget.is_empty() || self.is_full() {
            return None;
        }
        self.made += 1;
        let id = self.made.to_string();
        self.items.push(Card {
            id: id.clone(),
            plugin: plugin.to_owned(),
            widget: widget.to_owned(),
            home,
            frame,
            ..Card::default()
        });
        Some(id)
    }

    pub fn put(&mut self, id: &str, home: Home, frame: Frame) -> bool {
        let Some(card) = self.items.iter_mut().find(|card| card.id == id) else {
            return false;
        };
        let has_changed = card.home != home || card.frame != frame;
        (card.home, card.frame) = (home, frame);
        has_changed
    }

    pub fn remove(&mut self, id: &str) -> Option<Card> {
        let at = self.items.iter().position(|card| card.id == id)?;
        Some(self.items.remove(at))
    }
}
