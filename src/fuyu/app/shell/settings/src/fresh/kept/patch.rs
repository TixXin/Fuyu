use std::{collections::BTreeMap, path::PathBuf};

use app_kernel::Preferences;
use app_shell_core::{bar::items::Placement, pages::layout::Dock};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value as Json, json};

fn patch_value(target: &mut Json, before: &Json, after: &Json) {
    if before == after {
        return;
    }
    match (target, before, after) {
        (Json::Object(dst), Json::Object(old), Json::Object(new)) => {
            for (key, next) in new {
                if let Some(prev) = old.get(key) {
                    if prev != next {
                        match dst.get_mut(key) {
                            Some(slot) => patch_value(slot, prev, next),
                            None => {
                                dst.insert(key.clone(), next.clone());
                            }
                        }
                    }
                } else {
                    dst.insert(key.clone(), next.clone());
                }
            }
            for key in old.keys() {
                if !new.contains_key(key) {
                    dst.remove(key);
                }
            }
        }
        (slot, _, next) => *slot = next.clone(),
    }
}

pub(super) fn edit_part<T, F>(
    kept: &Preferences,
    section: &str,
    clean: fn(T) -> T,
    apply: F,
) -> Result<Option<PathBuf>, String>
where
    T: Default + Clone + Serialize + DeserializeOwned,
    F: FnOnce(&mut T) -> bool,
{
    kept.edit(|parts| {
        let raw = parts.get(section);
        if let Some(value) = raw
            && !value.is_object()
        {
            return Err(format!("the settings of {section} cannot be understood"));
        }
        let had_section = raw.is_some();
        let mut target = raw.cloned().unwrap_or_else(|| json!({}));
        let current = match raw {
            Some(value) => serde_json::from_value::<T>(value.clone())
                .map(clean)
                .map_err(|error| format!("the settings of {section} cannot be understood: {error}"))?,
            None => T::default(),
        };
        let mut next = current.clone();
        if !apply(&mut next) {
            return Ok(None);
        }
        let before = serde_json::to_value(&current).map_err(|error| error.to_string())?;
        let after = serde_json::to_value(&next).map_err(|error| error.to_string())?;
        patch_value(&mut target, &before, &after);
        if had_section || target != json!({}) {
            parts.insert(section.to_owned(), target);
        }
        Ok(None)
    })
}

pub(super) fn edit_page_seat(
    kept: &Preferences,
    page: &str,
    hidden: bool,
    dock: Dock,
) -> Result<Option<PathBuf>, String> {
    kept.edit(|parts| {
        let had_island = parts.contains_key("island");
        let mut island = match parts.get("island") {
            None => Map::new(),
            Some(value) => value
                .as_object()
                .cloned()
                .ok_or_else(|| "the settings of island cannot be understood".to_owned())?,
        };
        let mut layout = match island.get("layout") {
            None => Map::new(),
            Some(value) => value
                .as_object()
                .cloned()
                .ok_or_else(|| "the settings of island.layout cannot be understood".to_owned())?,
        };
        let mut hidden_pages: Vec<String> = match layout.get("hidden") {
            None => Vec::new(),
            Some(value) => serde_json::from_value(value.clone())
                .map_err(|_| "the settings of island.layout.hidden cannot be understood".to_owned())?,
        };
        let mut docks: BTreeMap<String, Dock> = match layout.get("docks") {
            None => BTreeMap::new(),
            Some(value) => serde_json::from_value(value.clone())
                .map_err(|_| "the settings of island.layout.docks cannot be understood".to_owned())?,
        };
        let before_hidden = hidden_pages.clone();
        let before_docks = docks.clone();
        hidden_pages.retain(|known| known != page);
        if hidden {
            hidden_pages.push(page.to_owned());
        }
        match dock {
            Dock::Top => {
                docks.remove(page);
            }
            side => {
                docks.insert(page.to_owned(), side);
            }
        }
        if hidden_pages != before_hidden {
            layout.insert(
                "hidden".to_owned(),
                serde_json::to_value(&hidden_pages).map_err(|error| error.to_string())?,
            );
        }
        if docks != before_docks {
            layout.insert(
                "docks".to_owned(),
                serde_json::to_value(&docks).map_err(|error| error.to_string())?,
            );
        }
        if hidden_pages != before_hidden || docks != before_docks {
            island.insert("layout".to_owned(), Json::Object(layout));
            if had_island || !island.is_empty() {
                parts.insert("island".to_owned(), Json::Object(island));
            }
        }
        Ok(None)
    })
}

pub(super) fn edit_bar_items(kept: &Preferences, items: &[Placement]) -> Result<Option<PathBuf>, String> {
    kept.edit(|parts| {
        let had_island = parts.contains_key("island");
        let mut island = match parts.get("island") {
            None => Map::new(),
            Some(value) => value
                .as_object()
                .cloned()
                .ok_or_else(|| "the settings of island cannot be understood".to_owned())?,
        };
        let raw_items = match island.get("bar_items") {
            None => None,
            Some(value) => Some(
                value
                    .as_array()
                    .ok_or_else(|| "invalid bar items list".to_owned())?,
            ),
        };
        if raw_items.is_none() && items.is_empty() {
            return Ok(None);
        }
        let mut previous: BTreeMap<String, Json> = raw_items
            .into_iter()
            .flatten()
            .filter_map(|value| Some((value.get("id")?.as_str()?.to_owned(), value.clone())))
            .collect();
        let mut next = Vec::with_capacity(items.len());
        for item in items {
            if let Some(mut value) = previous.remove(&item.id)
                && let Some(obj) = value.as_object_mut()
            {
                obj.insert(
                    "zone".to_owned(),
                    serde_json::to_value(item.zone).map_err(|error| error.to_string())?,
                );
                obj.insert("hidden".to_owned(), Json::Bool(item.hidden));
                obj.insert("in_more".to_owned(), Json::Bool(item.in_more));
                next.push(value);
            } else {
                next.push(serde_json::to_value(item).map_err(|error| error.to_string())?);
            }
        }
        island.insert("bar_items".to_owned(), Json::Array(next));
        if had_island || !island.is_empty() {
            parts.insert("island".to_owned(), Json::Object(island));
        }
        Ok(None)
    })
}
