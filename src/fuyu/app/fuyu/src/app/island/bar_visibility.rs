use std::collections::BTreeSet;

use app_shell_core::bar::items::{Offered, Placement, arrange};
use app_shell_settings::{BarItemsSave, Desk, Source};
use futures::channel::mpsc::UnboundedSender;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::app::Event;

#[cfg(test)]
mod tests;

pub(super) fn save(
    desk: &Desk,
    events: &UnboundedSender<Event>,
    id: &str,
    original: &[Placement],
    offered: &[Offered],
    proposed: &[Placement],
) -> Result<BarItemsSave, String> {
    let changed = visibility_changed(id, original, offered, proposed);
    let preview_has_extra_items = matches!(changed, Ok(false)) && original != proposed;
    let result = changed.and_then(|changed| desk.set_bar_items(original, if changed { proposed } else { original }));
    match result {
        Ok(BarItemsSave::Saved) => {}
        Ok(BarItemsSave::Unchanged) if !preview_has_extra_items => {}
        _ => drop(events.unbounded_send(Event::Tastes)),
    }
    result
}

fn visibility_changed(
    id: &str,
    original: &[Placement],
    offered: &[Offered],
    proposed: &[Placement],
) -> Result<bool, String> {
    let mut ids = BTreeSet::new();
    if offered.iter().any(|item| item.id.trim().is_empty() || !ids.insert(item.id.as_str())) {
        return Err("invalid bar menu candidates".to_owned());
    }
    if !ids.contains(id) {
        return Err("bar menu item unavailable".to_owned());
    }
    let wanted = proposed.iter().find(|item| item.id == id).ok_or("missing bar menu item")?;
    let mut expected = arrange(offered, original);
    let target = expected.iter_mut().find(|item| item.id == id).ok_or("missing bar menu item")?;
    let changed = target.hidden != wanted.hidden;
    target.hidden = wanted.hidden;
    if expected.as_slice() != proposed {
        return Err("expected only a bar visibility change".to_owned());
    }
    Ok(changed)
}

pub(super) fn legacy(fields: &mut Map<String, Value>, items: &[Placement]) -> Result<(), String> {
    if items.is_empty() {
        return Err("empty bar menu choice".to_owned());
    }
    let stored: &[Value] = match fields.get("bar_items") {
        None => &[],
        Some(Value::Array(items)) => items,
        Some(_) => return Err("invalid bar items list".to_owned()),
    };
    let mut saved = stored.iter().peekable();
    let mut ids = BTreeSet::new();
    let mut changes = 0usize;
    let mut next = Vec::with_capacity(items.len());
    for item in items {
        if item.id.trim().is_empty() || !ids.insert(item.id.as_str()) {
            return Err("invalid bar item ID".to_owned());
        }
        let Some(raw) = saved.next_if(|raw| raw["id"] == item.id.as_str()) else {
            if item.in_more {
                return Err("unexpected bar menu placement".to_owned());
            }
            changes += usize::from(item.hidden);
            next.push(json!(item));
            continue;
        };
        if !raw.get("zone").is_some_and(Value::is_string) {
            return Err("invalid bar item zone".to_owned());
        }
        let before = Placement::deserialize(raw).map_err(|_| "invalid bar item")?;
        if before.zone != item.zone || before.in_more != item.in_more {
            return Err("bar item placement changed".to_owned());
        }
        let mut value = raw.clone();
        if before.hidden != item.hidden {
            changes += 1;
            value["hidden"] = Value::Bool(item.hidden);
        }
        next.push(value);
    }
    if saved.next().is_some() || changes > 1 {
        return Err("ambiguous bar menu change".to_owned());
    }
    fields.insert("bar_items".to_owned(), Value::Array(next));
    Ok(())
}
