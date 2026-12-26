use std::collections::{BTreeMap, BTreeSet};

use app_kernel::Preferences;
use app_shell_core::bar::items::Placement;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ISLAND;
use crate::BarItemsSave;

const ITEMS: &str = "bar_items";

fn check_ids(items: &[Placement]) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for item in items {
        if item.id.trim().is_empty() {
            return Err("empty bar item ID".to_owned());
        }
        if !seen.insert(item.id.as_str()) {
            return Err("duplicate bar item ID".to_owned());
        }
    }
    Ok(())
}

fn stored(parts: &Map<String, Value>) -> Result<&[Value], String> {
    let Some(island) = parts.get(ISLAND) else {
        return Ok(&[]);
    };
    let fields = island.as_object().ok_or("invalid island settings")?;
    match fields.get(ITEMS) {
        None => Ok(&[]),
        Some(Value::Array(items)) => Ok(items),
        Some(_) => Err("invalid bar items list".to_owned()),
    }
}

fn placement(value: &Value) -> Result<Placement, String> {
    if !value.get("zone").is_some_and(Value::is_string) {
        return Err("invalid bar item or zone".to_owned());
    }
    Placement::deserialize(value).map_err(|_| "invalid bar item".to_owned())
}

fn reordered(raw: &[Value], current: &[Placement], proposed: &[Placement]) -> Result<Value, String> {
    if proposed.is_empty() {
        for value in raw {
            let fields = value.as_object().ok_or("invalid bar item")?;
            if fields.keys().any(|key| !matches!(key.as_str(), "id" | "zone" | "hidden" | "in_more")) {
                return Err("reset would discard unknown bar item fields".to_owned());
            }
        }
        return Ok(Value::Array(Vec::new()));
    }
    let mut previous: BTreeMap<_, _> = current
        .iter()
        .zip(raw)
        .map(|(item, value)| (item.id.as_str(), (item, value)))
        .collect();
    let mut next = Vec::with_capacity(proposed.len());
    for item in proposed {
        let Some((before, value)) = previous.remove(item.id.as_str()) else {
            next.push(json!(item));
            continue;
        };
        let mut value = value.clone();
        if item.zone != before.zone {
            value["zone"] = json!(item.zone);
        }
        if item.hidden != before.hidden {
            value["hidden"] = Value::Bool(item.hidden);
        }
        if item.in_more != before.in_more {
            value["in_more"] = Value::Bool(item.in_more);
        }
        next.push(value);
    }
    if !previous.is_empty() {
        return Err("incomplete arrangement omits saved bar items".to_owned());
    }
    Ok(Value::Array(next))
}

pub(super) fn save(
    kept: &Preferences,
    original: &[Placement],
    proposed: &[Placement],
) -> Result<BarItemsSave, String> {
    check_ids(original)?;
    check_ids(proposed)?;
    kept.edit(|parts| {
        let raw = stored(parts)?;
        let current = raw.iter().map(placement).collect::<Result<Vec<_>, _>>()?;
        check_ids(&current)?;
        if current.as_slice() == proposed {
            return Ok(BarItemsSave::Unchanged);
        }
        if current.as_slice() != original {
            return Ok(BarItemsSave::Conflict);
        }
        let next = reordered(raw, &current, proposed)?;
        let island = parts.entry(ISLAND).or_insert_with(|| json!({}));
        island[ITEMS] = next;
        Ok(BarItemsSave::Saved)
    })
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use app_kernel::Preferences;
    use app_shell_core::bar::items::{Placement, Zone};
    use serde_json::{Value, json};

    use crate::{
        BarItemsSave::{Conflict, Saved, Unchanged},
        Desk, Source,
    };

    fn notifications(kept: &Preferences) -> Arc<AtomicUsize> {
        let count = Arc::new(AtomicUsize::new(0));
        let heard = Arc::clone(&count);
        kept.on_change(move |part| {
            assert_eq!(part, "island");
            heard.fetch_add(1, Ordering::Relaxed);
        });
        count
    }

    #[test]
    fn a_drop_keeps_later_sizes_absent_items_and_extra_fields_by_id() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("settings.json");
        let kept = Preferences::open(path.clone()).0;
        let items = json!([
            {"id":"first#bar", "zone":"left", "extra":{"mark":1}},
            {"id":"away#bar", "zone":"left"},
            {"id":"second#bar", "zone":"right", "hidden":true, "in_more":true},
            {"id":"third#bar", "zone":"right", "in_more":true}
        ]);
        kept.set("island", &json!({"bar_items":items})).unwrap();
        let desk = Desk::new(kept.clone());
        let source: &dyn Source = &desk;
        let original = source.island().0.bar_items;
        let mut proposed = original.clone();
        proposed.swap(0, 1);
        proposed[1].zone = Zone::Center;
        let mut latest = json!({
            "bar_items":items, "bar_mode":"fixed", "bar_fixed_width":631,
            "panel":{"width":900, "height":400},
            "page_sizes":{"other#page":{"width":710, "height":330}},
            "future":{"enabled":true}
        });
        latest["bar_items"][0]["extra"]["mark"] = json!(2);
        kept.set("island", &latest).unwrap();
        let count = notifications(&kept);
        assert_eq!(source.set_bar_items(&original, &proposed), Ok(Saved));
        assert_eq!(source.set_bar_items(&original, &proposed), Ok(Unchanged));
        assert_eq!(source.set_bar_items(&original, &[]), Ok(Conflict));
        assert_eq!(count.load(Ordering::Relaxed), 1);
        latest["bar_items"].as_array_mut().unwrap().swap(0, 1);
        latest["bar_items"][1]["zone"] = json!("center");
        let again = Preferences::open(path).0;
        assert_eq!(again.get::<Value>("island").unwrap(), Some(latest));
        let reopened = Desk::new(again);
        let mut visible = reopened.island().0.bar_items;
        assert_eq!(visible, proposed);
        visible[2].hidden = false;
        visible[3].in_more = false;
        assert_eq!(reopened.set_bar_items(&proposed, &visible), Ok(Saved));
        assert_eq!(reopened.island().0.bar_items, visible);
    }

    #[test]
    fn missing_settings_are_auto_and_only_an_explicit_reset_clears_the_order() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("settings.json");
        let kept = Preferences::open(path.clone()).0;
        let desk = Desk::new(kept.clone());
        let first = [Placement::new("one#bar", Zone::Left)];
        let other = [Placement::new("one#bar", Zone::Right)];
        assert_eq!(desk.set_bar_items(&[], &[]), Ok(Unchanged));
        assert_eq!(desk.set_bar_items(&first, &other), Ok(Conflict));
        assert!(!path.exists());
        assert_eq!(desk.set_bar_items(&[], &first), Ok(Saved));
        assert_eq!(kept.get::<Value>("island").unwrap(), Some(json!({"bar_items":first})));
        assert_eq!(desk.set_bar_items(&[], &other), Ok(Conflict));
        assert_eq!(desk.set_bar_items(&first, &[]), Ok(Saved));
        assert!(desk.island().0.bar_items.is_empty());
        kept.set("island", &json!({"future":42})).unwrap();
        assert_eq!(desk.set_bar_items(&[], &[]), Ok(Unchanged));
        assert_eq!(kept.get::<Value>("island").unwrap(), Some(json!({"future":42})));
        assert_eq!(desk.set_bar_items(&[], &other), Ok(Saved));
        assert_eq!(kept.get::<Value>("island").unwrap(), Some(json!({"future":42, "bar_items":other})));
    }

    #[test]
    fn bad_data_and_incomplete_drafts_never_replace_the_original() {
        let home = tempfile::tempdir().unwrap();
        let kept = Preferences::open(home.path().join("settings.json")).0;
        let desk = Desk::new(kept.clone());
        let item = Placement::new("one#bar", Zone::Left);
        let duplicate = [item.clone(), item.clone()];
        for bad in [
            Value::Null,
            json!({"bar_items":null}),
            json!({"bar_items":{}}),
            json!({"bar_items":[["one#bar", "left"]]}),
            json!({"bar_items":[{"zone":"left"}]}),
            json!({"bar_items":[{"id":" ", "zone":"left"}]}),
            json!({"bar_items":[{"id":"one#bar", "zone":"private-value"}]}),
            json!({"bar_items":[{"id":"one#bar", "zone":"left", "hidden":1}]}),
            json!({"bar_items":duplicate}),
        ] {
            kept.set("island", &bad).unwrap();
            let error = desk.set_bar_items(&[], &[]).unwrap_err();
            assert!(!error.contains("private-value"));
            assert_eq!(kept.get::<Value>("island").unwrap(), Some(bad));
        }
        let before = json!({"bar_items":[item, {"id":"away#bar","zone":"right","custom":1}]});
        kept.set("island", &before).unwrap();
        let original = desk.island().0.bar_items;
        let count = notifications(&kept);
        assert!(desk.set_bar_items(&duplicate, &original).is_err());
        assert!(desk.set_bar_items(&original, &duplicate).is_err());
        assert!(desk.set_bar_items(&original, &original[..1]).is_err());
        assert!(desk.set_bar_items(&original, &[]).is_err());
        assert_eq!(kept.get::<Value>("island").unwrap(), Some(before));
        assert_eq!(count.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn failed_write_leaves_memory_and_listeners_untouched() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("settings.json");
        let kept = Preferences::open(path.clone()).0;
        let count = notifications(&kept);
        std::fs::create_dir(path).unwrap();
        let desk = Desk::new(kept.clone());
        let proposed = [Placement::new("one#bar", Zone::Right)];
        assert!(desk.set_bar_items(&[], &proposed).is_err());
        assert_eq!(kept.get::<Value>("island").unwrap(), None);
        assert_eq!(count.load(Ordering::Relaxed), 0);
    }
}
