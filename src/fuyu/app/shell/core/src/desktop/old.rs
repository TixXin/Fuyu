use std::collections::BTreeSet;

use serde::{Deserialize, Deserializer};

use super::{
    MARGIN,
    cards::Cards,
    fit::usual,
    frame::{Frame, grid},
    ground::Home,
    settings::{DesktopSettings, Saved},
};
use crate::board::{layout::Maybe, size::WidgetSize};

const LARGE: (f64, f64) = (480.0, 304.0);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brought {
    pub saved: Saved,
    pub left_behind: Vec<String>,
}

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
    pub fn bring(self, owner: impl Fn(&str, Option<&str>) -> Option<(String, String)>) -> Brought {
        let settings = DesktopSettings {
            on: self.enabled,
            locked: self.locked,
        };
        let everywhere = named(self.monitor_key.as_deref()).unwrap_or_default();
        let (mut left_behind, mut seen) = (Vec::new(), BTreeSet::new());
        let cards = self.widgets.map(|found| {
            let mut cards = Cards::default();
            for card in found {
                if card.hidden || card.id.trim().is_empty() || !seen.insert(card.id.clone()) {
                    continue;
                }
                let key = named(card.monitor_key.as_deref()).unwrap_or(everywhere);
                let home = Home {
                    id: String::new(),
                    key: key.to_owned(),
                };
                let new = owner(card.widget(), named(card.plugin_id.as_deref()));
                let put = new
                    .and_then(|(plugin, widget)| cards.add(&plugin, &widget, home, card.frame()));
                if put.is_none() {
                    left_behind.push(card.widget().to_owned());
                }
            }
            cards
        });
        Brought {
            saved: Saved {
                settings,
                cards: cards.unwrap_or_default(),
            },
            left_behind,
        }
    }
}
