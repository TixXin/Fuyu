use std::collections::BTreeSet;

use app_kernel::Preferences;
use app_shell_core::desktop::{cards::Card, edit::merge, frame::Frame, settings::Saved};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::DESKTOP;

#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopSave {
    Saved,
    Unchanged,
    Conflict,
}

fn items(raw: &Value) -> Result<&[Value], String> {
    match raw.get("items") {
        None => Ok(&[]),
        Some(Value::Array(items)) => Ok(items),
        Some(_) => Err("invalid desktop card list".to_owned()),
    }
}

fn read(raw: Option<&Value>) -> Result<Saved, String> {
    let Some(raw) = raw else { return Ok(Saved::default()) };
    if !raw.is_object() {
        return Err("invalid desktop settings".to_owned());
    }
    let saved = Saved::deserialize(raw).map_err(|_| "invalid desktop settings".to_owned())?;
    let raw = items(raw)?;
    if saved.cards.items.len() != raw.len() || saved.cards.made > u64::MAX / 2 {
        return Err("invalid desktop card list".to_owned());
    }
    let mut ids = BTreeSet::new();
    for (value, card) in raw.iter().zip(&saved.cards.items) {
        if !value.is_object()
            || value.get("click_through").is_some_and(|v| !v.is_boolean())
            || value.get("home").is_some_and(|v| !v.is_object())
            || value.get("settings").is_some_and(|v| !v.is_object())
            || (value.get("id").is_some() && (card.id.trim().is_empty() || !ids.insert(&card.id)))
            || (card.frame != Frame::default() && !card.frame.is_good())
        {
            return Err("invalid desktop card".to_owned());
        }
    }
    let saved = saved.cleaned();
    if saved.cards.items.len() != raw.len() {
        return Err("invalid desktop card list".to_owned());
    }
    Ok(saved)
}

fn patch(raw: &mut Value, before: &Value, after: &Value) {
    if before == after {
        return;
    }
    let (Some(fields), Some(old), Some(new)) = (raw.as_object_mut(), before.as_object(), after.as_object()) else {
        raw.clone_from(after);
        return;
    };
    for key in old.keys().filter(|key| !new.contains_key(*key)) {
        fields.remove(key);
    }
    for (key, value) in new {
        match (old.get(key), fields.get_mut(key)) {
            (Some(was), _) if was == value => {}
            (Some(was), Some(field)) => patch(field, was, value),
            _ => {
                fields.insert(key.clone(), value.clone());
            }
        }
    }
}

fn encoded(card: &Card) -> Result<Value, String> {
    if !serde_json::to_vec(&card.settings).is_ok_and(|bytes| bytes.len() <= 65536) {
        return Err("desktop card settings too large".to_owned());
    }
    serde_json::to_value(card).map_err(|error| error.to_string())
}

fn write(parts: &mut Map<String, Value>, current: &Saved, next: &Saved) -> Result<(), String> {
    let raw = parts.entry(DESKTOP).or_insert_with(|| json!({}));
    if current.settings.on != next.settings.on {
        raw["on"] = Value::Bool(next.settings.on);
    }
    if current.settings.locked != next.settings.locked {
        raw["locked"] = Value::Bool(next.settings.locked);
    }
    if current.cards != next.cards {
        let old = items(raw)?;
        let structure_changed = current.cards.made != next.cards.made
            || current.cards.items.iter().map(|c| &c.id).ne(next.cards.items.iter().map(|c| &c.id));
        let mut list = Vec::with_capacity(next.cards.items.len());
        for card in &next.cards.items {
            let Some(i) = current.cards.items.iter().position(|c| c.id == card.id) else {
                list.push(encoded(card)?);
                continue;
            };
            let before = &current.cards.items[i];
            let mut value = old[i].clone();
            if before != card {
                patch(&mut value, &encoded(before)?, &encoded(card)?);
            }
            if structure_changed && value.get("id").is_none() {
                value["id"] = Value::String(card.id.clone());
            }
            list.push(value);
        }
        raw["items"] = Value::Array(list);
        if structure_changed && raw.get("made").and_then(Value::as_u64).unwrap_or_default() != next.cards.made {
            raw["made"] = Value::from(next.cards.made);
        }
    }
    if &read(Some(raw))? != next {
        return Err("desktop changes cannot be stored without loss".to_owned());
    }
    Ok(())
}

pub(super) fn save(
    kept: &Preferences,
    original: &Saved,
    proposed: &Saved,
) -> Result<DesktopSave, String> {
    kept.edit(|parts| {
        let current = read(parts.get(DESKTOP))?;
        let merged = merge(original, &current, proposed)?;
        let changed = merged.desktop != current;
        if changed {
            write(parts, &current, &merged.desktop)?;
        }
        Ok(if merged.conflict {
            DesktopSave::Conflict
        } else if changed {
            DesktopSave::Saved
        } else {
            DesktopSave::Unchanged
        })
    })
}

#[cfg(test)]
mod tests;
