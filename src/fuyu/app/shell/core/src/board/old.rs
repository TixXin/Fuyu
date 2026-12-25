use std::collections::BTreeSet;

use serde::{Deserialize, Deserializer};

use super::{
    layout::{ITEMS_MOST, Layout, Maybe},
    size::WidgetSize,
};
use crate::number::round_half_up;

const HOME: &str = "fuyu";
const VERSION: f64 = 1.0;
const PANELS_MOST: usize = 24;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OldItem {
    pub widget: String,
    pub size: WidgetSize,
    pub new_page: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OldBoard {
    pub items: Option<Vec<OldItem>>,
}

#[derive(Deserialize)]
struct File {
    version: f64,
    panels: Vec<Maybe<Panel>>,
}

#[derive(Deserialize)]
struct Panel {
    id: String,
    mode: Option<Maybe<String>>,
    items: Option<Maybe<Vec<Maybe<Stored>>>>,
}

#[derive(Deserialize)]
struct Stored {
    widget: String,
    size: WidgetSize,
    x: Option<Maybe<f64>>,
    y: Option<Maybe<f64>>,
    #[serde(rename = "pageBreak")]
    page_break: Option<Maybe<bool>>,
}

fn good<Value>(value: Option<Maybe<Value>>) -> Option<Value> {
    value.and_then(Maybe::good)
}

fn whole(value: Option<Maybe<f64>>) -> f64 {
    good(value).map_or(0.0, |value| round_half_up(value).max(0.0))
}

impl Panel {
    fn items(self) -> Vec<OldItem> {
        let is_free = good(self.mode).as_deref() == Some("free");
        let stored = good(self.items).unwrap_or_default();
        let mut placed: Vec<_> = stored
            .into_iter()
            .filter_map(Maybe::good)
            .filter(|item| !item.widget.is_empty())
            .take(ITEMS_MOST)
            .map(|item| {
                let made = OldItem {
                    widget: item.widget,
                    size: item.size,
                    new_page: good(item.page_break) == Some(true),
                };
                (whole(item.x), whole(item.y), made)
            })
            .collect();
        if is_free {
            placed.sort_by(|one, two| one.0.total_cmp(&two.0).then(one.1.total_cmp(&two.1)));
        }
        placed.into_iter().map(|(_, _, item)| item).collect()
    }
}

impl<'de> Deserialize<'de> for OldBoard {
    fn deserialize<Source: Deserializer<'de>>(source: Source) -> Result<Self, Source::Error> {
        let file = Maybe::<File>::deserialize(source)?.good();
        let Some(file) = file.filter(|file| file.version == VERSION) else {
            return Ok(Self::default());
        };
        let mut seen = BTreeSet::new();
        let mut panels: Vec<_> = file
            .panels
            .into_iter()
            .filter_map(Maybe::good)
            .filter(|panel| !panel.id.is_empty() && seen.insert(panel.id.clone()))
            .take(PANELS_MOST)
            .collect();
        if panels.is_empty() {
            return Ok(Self::default());
        }
        let home = panels.iter().position(|panel| panel.id == HOME);
        let panel = panels.swap_remove(home.unwrap_or(0));
        Ok(Self {
            items: Some(panel.items()),
        })
    }
}

impl OldBoard {
    pub fn layout(self, owner: impl Fn(&str) -> Option<(String, String)>) -> Option<Layout> {
        let items = self.items?;
        let held = !items.is_empty();
        let mut layout = Layout::default();
        let mut opens = false;
        for item in items {
            opens |= item.new_page;
            let Some((plugin, widget)) = owner(&item.widget) else {
                continue;
            };
            if layout.add(&plugin, &widget, item.size).is_some()
                && let Some(made) = layout.items.last_mut()
            {
                made.new_page = opens;
                opens = false;
            }
        }
        layout.clear_stray_page();
        (!held || !layout.items.is_empty()).then_some(layout)
    }
}
