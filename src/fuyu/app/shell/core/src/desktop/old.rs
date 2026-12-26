use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer};

use super::{
    MARGIN,
    cards::{Card, Cards},
    fit::usual,
    frame::{Frame, grid},
    ground::Home,
    settings::DesktopSettings,
};
use crate::board::{layout::Maybe, size::WidgetSize};

const LARGE: (f64, f64) = (480.0, 304.0);

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OldDesktop {
    enabled: bool,
    locked: bool,
    monitor_key: Option<String>,
    #[serde(deserialize_with = "readable")]
    widgets: Option<Vec<Stored>>,
}

fn readable<'de, Source: Deserializer<'de>>(
    source: Source,
) -> Result<Option<Vec<Stored>>, Source::Error> {
    let found = Option::<Vec<Maybe<Stored>>>::deserialize(source)?;
    Ok(found.map(|all| all.into_iter().filter_map(Maybe::good).collect()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    id: String,
    widget_id: Option<String>,
    plugin_id: Option<String>,
    size: Option<String>,
    x: Option<f64>,
    y: Option<f64>,
    width: Option<f64>,
    height: Option<f64>,
    monitor_key: Option<String>,
    #[serde(default)]
    hidden: bool,
}

fn named(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|text| !text.is_empty())
}

impl Stored {
    fn widget(&self) -> &str {
        named(self.widget_id.as_deref()).unwrap_or(self.id.trim())
    }

    fn frame(&self) -> Frame {
        let size = self.size.as_deref().unwrap_or_default();
        let (width, height) = if size == "xl" {
            LARGE
        } else {
            usual(WidgetSize::named(size).unwrap_or_default())
        };
        let start = |value: Option<f64>| value.map_or(MARGIN, |value| grid(value).max(0.0));
        Frame::new(
            start(self.x),
            start(self.y),
            self.width.unwrap_or(width),
            self.height.unwrap_or(height),
        )
        .sized()
    }
}

impl OldDesktop {
    pub const fn settings(&self) -> DesktopSettings {
        DesktopSettings {
            on: self.enabled,
            locked: self.locked,
        }
    }

    pub const fn was_used(&self) -> bool {
        self.widgets.is_some()
    }

    pub fn bring(
        &self,
        cards: &mut Cards,
        came: &mut BTreeMap<String, String>,
        owner: impl Fn(&str, Option<&str>) -> Option<(String, String)>,
    ) -> usize {
        let everywhere = named(self.monitor_key.as_deref()).unwrap_or_default();
        let there: Vec<Card> = cards.items.clone();
        let mut waiting = BTreeSet::new();
        for card in self.widgets.iter().flatten() {
            let id = card.id.trim();
            if card.hidden || id.is_empty() || came.contains_key(id) || waiting.contains(id) {
                continue;
            }
            let key = named(card.monitor_key.as_deref()).unwrap_or(everywhere);
            let frame = card.frame();
            let is_taken = there
                .iter()
                .any(|other| other.home.key == key && other.frame.meets(&frame, 0.0));
            let home = Home {
                id: String::new(),
                key: key.to_owned(),
            };
            let new = owner(card.widget(), named(card.plugin_id.as_deref()));
            let put = new.and_then(|(plugin, widget)| {
                let frame = if is_taken { Frame::default() } else { frame };
                cards.add(&plugin, &widget, home, frame)
            });
            match put {
                Some(put) => drop(came.insert(id.to_owned(), put)),
                None => {
                    waiting.insert(id);
                }
            }
        }
        waiting.len()
    }
}
