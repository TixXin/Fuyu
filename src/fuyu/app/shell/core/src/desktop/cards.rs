mod number;

use serde::{Deserialize, Deserializer, Serialize};

use super::{MOST, frame::Frame, ground::Home};
use crate::board::layout::{Maybe, Setting, Settings, zero};

pub(super) const MAX_NUMBER: u64 = u64::MAX / 2;
const SETTINGS_MOST: usize = 64;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Card {
    #[serde(default)]
    pub id: String,
    pub plugin: String,
    pub widget: String,
    #[serde(default)]
    pub home: Home,
    #[serde(
        default,
        deserialize_with = "read_click_through",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub click_through: bool,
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

fn read_click_through<'de, Source: Deserializer<'de>>(source: Source) -> Result<bool, Source::Error> {
    Ok(Maybe::<bool>::deserialize(source)?.good().unwrap_or_default())
}

impl Cards {
    pub fn cleaned(mut self) -> Self {
        self.items
            .retain(|card| !card.plugin.trim().is_empty() && !card.widget.trim().is_empty());
        self.items.truncate(MOST);
        self.repair_numbers();
        for card in &mut self.items {
            card.frame = if card.frame.is_good() {
                card.frame.sized()
            } else {
                Frame::default()
            };
            card.settings = std::mem::take(&mut card.settings)
                .into_iter()
                .filter(|(name, value)| {
                    let is_broken = matches!(value, Setting::Number(number) if !number.is_finite());
                    !name.is_empty() && !is_broken
                })
                .take(SETTINGS_MOST)
                .collect();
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
        self.next_number().is_none()
    }

    pub fn add(&mut self, plugin: &str, widget: &str, home: Home, frame: Frame) -> Option<String> {
        if plugin.trim().is_empty() || widget.trim().is_empty() {
            return None;
        }
        self.made = self.next_number()?;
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

    pub fn set_click_through(&mut self, id: &str, on: bool) -> bool {
        let Some(card) = self.items.iter_mut().find(|card| card.id == id) else {
            return false;
        };
        let changed = card.click_through != on;
        card.click_through = on;
        changed
    }

    pub fn remove(&mut self, id: &str) -> Option<Card> {
        let at = self.items.iter().position(|card| card.id == id)?;
        Some(self.items.remove(at))
    }
}

#[cfg(test)]
mod tests {
    use crate::desktop::settings::Saved;

    #[test]
    fn click_through_round_trips_on_one_copy_without_touching_its_settings() {
        let old = r#"{"on":true,"locked":true,"items":[
            {"id":"1","plugin":"p","widget":"w","home":{"id":"main"},
             "left":16,"top":32,"width":208,"height":144,
             "settings":{"click_through":false,"city":"Paris"},"revision":7},
            {"id":"2","plugin":"p","widget":"w","click_through":"bad"}
        ]}"#;
        let original = serde_json::from_str::<Saved>(old).unwrap().cleaned();
        assert_eq!(original.cards.items.len(), 2);
        assert!(original.cards.items.iter().all(|card| !card.click_through));
        let mut saved = original.clone();
        assert!(!saved.cards.set_click_through("missing", true));
        assert!(saved.cards.set_click_through("1", true));
        let json = serde_json::to_value(&saved).unwrap();
        assert_eq!(json["items"][0]["click_through"], true);
        assert_eq!(json["items"][0]["settings"]["click_through"], false);
        assert!(json["items"][1].get("click_through").is_none());
        let mut reopened = serde_json::from_value::<Saved>(json).unwrap().cleaned();
        assert_eq!(reopened, saved);
        assert!(reopened.cards.set_click_through("1", false));
        assert_eq!(reopened, original);
    }
}
