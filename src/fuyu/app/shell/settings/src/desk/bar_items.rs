mod candidates;
mod plan;

use std::collections::{BTreeMap, BTreeSet};

use app_kernel::Preferences;
use app_shell_core::bar::items::{Offered, Placement};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ISLAND;
use crate::{BarItemsSave, BarMoveSave};
pub use plan::BarMove;

const ITEMS: &str = "bar_items";

fn check_id(id: &str) -> Result<(), String> {
    if id.trim().is_empty() {
        return Err("empty bar item ID".to_owned());
    }
    Ok(())
}

fn check_ids(items: &[Placement]) -> Result<(), String> {
    check_keys(items.iter().map(|item| item.id.as_str()))
}

fn check_keys<'a>(ids: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for id in ids {
        check_id(id)?;
        if !seen.insert(id) {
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

enum Removal<'a> {
    None,
    Only(&'a str),
    Added(&'a BTreeSet<&'a str>),
    These(&'a BTreeSet<&'a str>),
    All,
}

fn reordered(
    raw: &[Value],
    current: &[Placement],
    proposed: &[Placement],
    removal: Removal<'_>,
) -> Result<Value, String> {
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
    for (id, (_, value)) in previous {
        match removal {
            Removal::All => {}
            Removal::Only(target) if target == id => {}
            Removal::Added(ids) | Removal::These(ids) if ids.contains(id) => {}
            _ => return Err("incomplete arrangement omits saved bar items".to_owned()),
        }
        let fields = value.as_object().ok_or("invalid bar item")?;
        if fields.keys().any(|key| !matches!(key.as_str(), "id" | "zone" | "hidden" | "in_more")) {
            if matches!(removal, Removal::Added(_)) {
                return Err("undo would discard unknown bar item fields".to_owned());
            }
            return Err("reset would discard unknown bar item fields".to_owned());
        }
    }
    Ok(Value::Array(next))
}

fn apply(
    parts: &mut Map<String, Value>,
    original: &[Placement],
    proposed: &[Placement],
    removal: Removal<'_>,
) -> Result<BarItemsSave, String> {
    check_ids(original)?;
    check_ids(proposed)?;
    let raw = stored(parts)?;
    let current = raw.iter().map(placement).collect::<Result<Vec<_>, _>>()?;
    check_ids(&current)?;
    if current.as_slice() == proposed && !matches!(removal, Removal::Added(_)) {
        return Ok(BarItemsSave::Unchanged);
    }
    if current.as_slice() != original {
        return Ok(BarItemsSave::Conflict);
    }
    let next = reordered(raw, &current, proposed, removal)?;
    let island = parts.entry(ISLAND).or_insert_with(|| json!({}));
    island[ITEMS] = next;
    Ok(BarItemsSave::Saved)
}

fn edit(
    kept: &Preferences,
    original: &[Placement],
    proposed: &[Placement],
    removal: Removal<'_>,
) -> Result<BarItemsSave, String> {
    kept.edit(|parts| apply(parts, original, proposed, removal))
}

pub(super) fn save(
    kept: &Preferences,
    original: &[Placement],
    proposed: &[Placement],
) -> Result<BarItemsSave, String> {
    edit(kept, original, proposed, Removal::None)
}

pub(super) fn reset_item(
    kept: &Preferences,
    original: &[Placement],
    id: &str,
) -> Result<BarItemsSave, String> {
    check_id(id)?;
    let proposed: Vec<_> = original.iter().filter(|item| item.id != id).cloned().collect();
    edit(kept, original, &proposed, Removal::Only(id))
}

pub(super) fn reset_all(
    kept: &Preferences,
    original: &[Placement],
) -> Result<BarItemsSave, String> {
    edit(kept, original, &[], Removal::All)
}

pub(super) fn undo_move(
    kept: &Preferences,
    saved: &[Placement],
    before: &[Placement],
    id: &str,
) -> Result<BarItemsSave, String> {
    check_id(id)?;
    let other = |item: &&Placement| item.id != id;
    if !saved.iter().any(|item| item.id == id)
        || saved.iter().filter(other).ne(before.iter().filter(other))
    {
        return Err("expected snapshots of a single bar item move".to_owned());
    }
    edit(kept, saved, before, Removal::Only(id))
}

enum Previous {
    NoIsland,
    NoItems,
    List,
}

struct WrittenMove {
    kept: Preferences,
    previous: Previous,
    original: Vec<Placement>,
    saved: Vec<Placement>,
}

pub struct BarMoveReceipt(Option<WrittenMove>);

pub(super) fn confirm(
    kept: &Preferences,
    plan: &BarMove,
    offered: &[Offered],
) -> Result<BarMoveSave, String> {
    plan.submit(offered, || replace_if(kept, plan.original(), plan.proposed(), Removal::None, || plan.active()))
}

pub(super) fn replace(
    kept: &Preferences,
    original: &[Placement],
    proposed: &[Placement],
) -> Result<BarMoveSave, String> {
    replace_if(kept, original, proposed, Removal::None, || true)
}

pub(super) fn clear(kept: &Preferences, original: &[Placement], ids: &[String]) -> Result<BarMoveSave, String> {
    let gone: BTreeSet<_> = ids.iter().map(String::as_str).collect();
    let left: Vec<_> = original.iter().filter(|item| !gone.contains(item.id.as_str())).cloned().collect();
    replace_if(kept, original, &left, Removal::These(&gone), || true)
}

fn replace_if(
    kept: &Preferences,
    original: &[Placement],
    proposed: &[Placement],
    removal: Removal<'_>,
    active: impl FnOnce() -> bool,
) -> Result<BarMoveSave, String> {
    let (result, previous) = kept.edit(|parts| {
        if !active() {
            return Ok((BarItemsSave::Conflict, Previous::List));
        }
        let previous = match parts.get(ISLAND) {
            None => Previous::NoIsland,
            Some(island) if island.get(ITEMS).is_none() => Previous::NoItems,
            Some(_) => Previous::List,
        };
        let result = apply(parts, original, proposed, removal)?;
        Ok((result, previous))
    })?;
    Ok(match result {
        BarItemsSave::Saved => BarMoveSave::Saved(BarMoveReceipt(Some(WrittenMove {
            kept: kept.clone(),
            previous,
            original: original.to_vec(),
            saved: proposed.to_vec(),
        }))),
        BarItemsSave::Unchanged => BarMoveSave::Unchanged,
        BarItemsSave::Conflict => BarMoveSave::Conflict,
    })
}

impl BarMoveReceipt {
    pub fn undo(&mut self) -> Result<BarItemsSave, String> {
        let Some(written) = &self.0 else {
            return Ok(BarItemsSave::Unchanged);
        };
        let added: BTreeSet<_> = written.saved.iter()
            .filter(|item| !written.original.iter().any(|old| old.id == item.id))
            .map(|item| item.id.as_str())
            .collect();
        let result = written.kept.edit(|parts| {
            let result = apply(parts, &written.saved, &written.original, Removal::Added(&added))?;
            if result == BarItemsSave::Saved && !matches!(written.previous, Previous::List) {
                let island = parts.get_mut(ISLAND).and_then(Value::as_object_mut)
                    .ok_or("invalid island settings")?;
                island.remove(ITEMS);
                if island.is_empty() && matches!(written.previous, Previous::NoIsland) {
                    parts.remove(ISLAND);
                }
            }
            Ok(result)
        })?;
        self.0 = None;
        Ok(result)
    }
}

#[cfg(test)]
mod move_tests;

#[cfg(test)]
mod tests;
